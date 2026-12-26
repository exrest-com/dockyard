// Checks the shelf page (ui/bar.html) in both looks: today's shelf, and the macOS dock with running programs.
// Clicks and drags are real mouse events sent to the page, so they take the same path as the owner's mouse.
// Run it from the project folder with PREVIEW_PORT=9821. It takes about a minute and a half, so it gives itself more time than the other scripts.
process.env.PREVIEW_LIMIT ??= "170";
const { look, end, style, sleep } = await import("./preview.mjs");

const bad = [];
const check = (ok, name, detail = "") => {
  console.log(ok ? "ok  " : "BAD ", name, detail);
  if (!ok) bad.push(name);
};
const logs = [];
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

// Today's look: five pinned programs, nothing running on the dock.
const plain = ["Notatnik", "Kalkulator", "Przeglądarka", "Ustawienia", "Poczta"].map((name, i) => ({ name, target: `C:\\app${i}.exe`, also: [] }));
// The dock: two pinned programs are running (one of them in use), one pinned is closed on the other side, a running one is not pinned.
const pins = [
  { name: "Browser", target: "C:\\browser.exe", also: ["c:\\browser.exe"] },
  { name: "Terminal", target: "C:\\term.exe", also: ["c:\\ter\\wt.exe"] },
  { name: "Calc", target: "C:\\calc.exe", also: [] },
  { name: "Mail", target: "C:\\mail.exe", also: [] },
];
const groups = [
  { target: "C:\\browser.exe", name: "Browser", windows: [{ id: 1, title: "Docs" }], active: true },
  { target: "C:\\ter\\WT.exe", name: "Terminal", windows: [{ id: 2, title: "sh" }], active: false },
  { target: "D:\\Game.exe", name: "Game", windows: [{ id: 3, title: "Game" }], active: false },
  { target: "D:\\Music.exe", name: "Music", windows: [{ id: 4, title: "a" }, { id: 5, title: "b" }], active: false },
];

const rects = (P, selector) => P.run(`return [...document.querySelectorAll(${JSON.stringify(selector)})].map((n) => { const r = n.getBoundingClientRect(); return { x: r.left, y: r.top, w: r.width, h: r.height, r: r.right, b: r.bottom }; })`);
const calls = (P, name) => P.run(`return calls.filter(([n]) => n === ${JSON.stringify(name)}).map(([, a]) => a)`);
const last = async (P, name) => (await calls(P, name)).at(-1);
const mouse = (P, type, x, y, button = "none", buttons = 0) => P.send("Input.dispatchMouseEvent", { type, x, y, button, buttons, clickCount: 1 });
const center = (P, selector, index) => P.run(`const r = document.querySelectorAll(${JSON.stringify(selector)})[${index}].getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]`);
const wait = (ms = 380) => sleep(ms);

/** Moves onto an icon, waits for the magnification to settle, then presses where the icon is now. */
async function tap(P, selector, index, button = "left") {
  const [x, y] = await center(P, selector, index);
  await mouse(P, "mouseMoved", x, y);
  await wait();
  const [px, py] = await center(P, selector, index);
  await mouse(P, "mousePressed", px, py, button, button === "right" ? 2 : 1);
  await mouse(P, "mouseReleased", px, py, button, 0);
  await wait(200);
}

const open = `fire("dock", { mode: "open", over: true }); await new Promise((r) => setTimeout(r, 300))`;

// 1. Today's look: the same pictures and positions as before the change (before.mjs took them from the committed page).
for (const scheme of ["dark", "light"]) {
  const P = await look("bar.html", { items: plain, groups: [], look: { style: style("dockyard"), docked: false } }, "bar", 1000, 200, scheme);
  logs.push(P.log);
  await P.run(`${open}; document.querySelectorAll(".app")[1].dispatchEvent(new PointerEvent("pointermove", { bubbles: true })); document.querySelectorAll(".app")[1].classList.add("near")`);
  const row = await rects(P, ".app");
  check(same(row.map((r) => r.x), [381, 429, 477, 525, 573]) && row.every((r) => r.y === 140 && r.w === 46), `today's look, ${scheme}: positions unchanged`, JSON.stringify(row.map((r) => r.x)));
  const dots = await P.run(`return [...document.querySelectorAll(".dot")].map((n) => getComputedStyle(n).display)`);
  check(dots.every((d) => d === "none") && (await P.run(`return document.getElementById("divider").hidden`)), `today's look, ${scheme}: no dots and no divider`);
  await P.shot(`dock-plain-${scheme}`);
  await P.run(`fire("groups", ${JSON.stringify(groups)})`);
  check((await rects(P, ".app")).length === 5, `today's look, ${scheme}: running programs are not shown`);
  P.log && logs.push(P.log);
}

// 2. The dock: states of the icons, the divider and the dots.
const dockedLook = { style: style("macos"), docked: true, explorer: "columns" };
for (const scheme of ["dark", "light"]) {
  const P = await look("bar.html", { items: pins, groups, look: dockedLook }, "bar", 1100, 200, scheme);
  logs.push(P.log);
  await P.run(open);
  const state = await P.run(`return { pins: [...document.querySelectorAll('.app[data-kind="pin"]')].map((n) => [n.dataset.name, n.classList.contains("running"), n.classList.contains("active"), getComputedStyle(n.querySelector(".dot")).display]), runs: [...document.querySelectorAll('.app[data-kind="run"]')].map((n) => n.dataset.name), divider: !document.getElementById("divider").hidden, docked: document.documentElement.hasAttribute("data-docked") }`);
  check(state.docked && state.divider, `dock, ${scheme}: docked and divider shown`);
  check(same(state.pins, [["Browser", true, true, "block"], ["Terminal", true, false, "block"], ["Calc", false, false, "none"], ["Mail", false, false, "none"]]), `dock, ${scheme}: pinned running, pinned closed, active`, JSON.stringify(state.pins));
  check(same(state.runs, ["Game", "Music"]), `dock, ${scheme}: running not pinned after the divider`, JSON.stringify(state.runs));
  await P.shot(`dock-states-${scheme}`);

  if (scheme === "dark") {
    // Clicks and right clicks send exactly the right commands.
    await tap(P, ".app", 0);
    check((await last(P, "click_app"))?.target === "C:\\browser.exe", "click on a running pinned program sends click_app with its group", JSON.stringify(await last(P, "click_app")));
    await tap(P, ".app", 2);
    check((await last(P, "launch"))?.target === "C:\\calc.exe", "click on a closed pinned program launches it", JSON.stringify(await last(P, "launch")));
    await tap(P, ".app", 0, "right");
    check(same(await last(P, "app_menu"), { target: "C:\\browser.exe", item: "C:\\browser.exe" }), "right click on a running pinned program: app_menu with the pinned item", JSON.stringify(await last(P, "app_menu")));
    await tap(P, ".app", 2, "right");
    check(same(await last(P, "show_menu"), { target: "C:\\calc.exe" }), "right click on a closed pinned program: today's menu", JSON.stringify(await last(P, "show_menu")));
    await tap(P, ".app", 4, "right");
    check(same(await last(P, "app_menu"), { target: "D:\\Game.exe", item: null }), "right click on a running program not pinned: app_menu without item", JSON.stringify(await last(P, "app_menu")));
    await tap(P, ".app", 5);
    check((await last(P, "click_app"))?.target === "D:\\Music.exe", "click on a running program not pinned sends click_app", JSON.stringify(await last(P, "click_app")));
    await mouse(P, "mouseMoved", ...(await center(P, ".app", 1)));
    await wait(200);
    check((await last(P, "hover_app"))?.target === "C:\\ter\\WT.exe", "pointer on a running pinned program sends hover_app", JSON.stringify(await last(P, "hover_app")));
  }

  if (scheme === "dark") {
    // Magnification: left end, middle and right end, with no overlaps and inside the side room.
    await P.run(`fire("dock", { mode: "open", over: false })`);
    await wait(600);
    const rest = await rects(P, ".app");
    const row = () => P.run(`return [...document.querySelectorAll(".app")].map((n) => { const r = n.getBoundingClientRect(); return { x: r.left, r: r.right, y: r.top, b: r.bottom, w: r.width }; })`);
    const shelf = () => P.run(`const r = document.getElementById("shelf").getBoundingClientRect(); return { x: r.left, r: r.right }`);
    const clean = (cells) => cells.slice(1).every((c, i) => c.x >= cells[i].r - 0.6);
    const roomOk = async (cells) => {
      const s = await shelf();
      return cells[0].x >= s.x - 90 && cells.at(-1).r <= s.r + 90 && cells[0].x >= 0 && cells.at(-1).r <= 1100;
    };
    for (const [index, name] of [[0, "left end"], [2, "middle"], [5, "right end"]]) {
      const [x, y] = await center(P, ".app", index);
      await mouse(P, "mouseMoved", x, y);
      await wait(600);
      const cells = await row();
      const peak = cells.reduce((best, c, i) => (c.w > cells[best].w ? i : best), 0);
      check(peak === index && cells[index].w > rest[index].w * 1.3, `magnification at the ${name}: the icon under the pointer grows`, `width ${Math.round(cells[index].w)} of ${rest[index].w}`);
      check(clean(cells), `magnification at the ${name}: no overlaps`);
      check(await roomOk(cells), `magnification at the ${name}: inside the side room`, JSON.stringify(cells.map((c) => Math.round(c.x))));
      check(Math.abs(cells[index].b - rest[index].b) < 1, `magnification at the ${name}: grows upwards from the bottom edge`);
      if (name === "middle") await P.shot(`dock-zoom-middle-${scheme}`);
    }
    await P.run(`fire("dock", { mode: "open", over: false })`);
    await wait(600);
    const back = await row();
    check(back.every((c, i) => Math.abs(c.w - rest[i].w) < 0.5), "pointer away: icons back to rest");
  }

  if (scheme === "dark") {
    // Reorder: the pinned Browser goes behind Calc. Positions are measured at rest, not while magnified.
    const [x0, y0] = await center(P, '.app[data-kind="pin"]', 0);
    await mouse(P, "mouseMoved", x0, y0);
    await wait(100);
    await mouse(P, "mousePressed", x0, y0, "left", 1);
    for (const step of [1, 2]) {
      const [x, y] = await center(P, '.app[data-kind="pin"]', step);
      for (let i = 1; i <= 8; i++) await mouse(P, "mouseMoved", x0 + ((x - x0) * i) / 8, y0, "none", 1);
      await wait(120);
    }
    const [xe, ye] = await center(P, '.app[data-kind="pin"]', 2);
    // A window changes its title in the middle of the drag: the icons stay where the person has moved them.
    await P.run(`fire("groups", ${JSON.stringify(groups)})`);
    await wait(50);
    await mouse(P, "mouseReleased", xe, ye, "left", 0);
    await wait(250);
    const order = (await last(P, "reorder"))?.targets;
    check(same(order, ["C:\\term.exe", "C:\\calc.exe", "C:\\browser.exe", "C:\\mail.exe"]), "reorder sends the new order of the pinned programs", JSON.stringify(order));
  }

  if (scheme === "dark") {
    // Pulling a running program that is not pinned into the pinned part pins it.
    const [x0, y0] = await center(P, '.app[data-kind="run"]', 0);
    await mouse(P, "mouseMoved", x0, y0);
    await wait(100);
    await mouse(P, "mousePressed", x0, y0, "left", 1);
    const [x, y] = await center(P, '.app[data-kind="pin"]', 3);
    for (let i = 1; i <= 10; i++) await mouse(P, "mouseMoved", x0 + ((x - x0) * i) / 10, y0 + ((y - y0) * i) / 10, "none", 1);
    await mouse(P, "mouseReleased", x, y, "left", 0);
    await wait(250);
    const pinned = await last(P, "toggle_app");
    check(same(pinned?.item, { name: "Game", target: "D:\\Game.exe" }), "running program dropped on the pinned part: toggle_app pins it", JSON.stringify(pinned));
    check(same((await last(P, "reorder"))?.targets, ["C:\\term.exe", "C:\\calc.exe", "C:\\browser.exe", "D:\\Game.exe", "C:\\mail.exe"]), "running program dropped on the pinned part: reorder puts it where it was dropped", JSON.stringify(await last(P, "reorder")));
  }

  if (scheme === "dark") {
    // A file held over the shelf: the space made for it stays where it is when some window changes.
    const kinds = `return [...document.querySelector("#items").children].map((n) => n.classList.contains("slot") ? "slot" : n.dataset.kind ?? "divider").join(" ")`;
    const [x] = await center(P, '.app[data-kind="pin"]', 1);
    await P.run(`fire("files-enter", { paths: ["C:\\\\new.exe"], x: ${x} })`);
    await wait(250);
    const before = await P.run(kinds);
    await P.run(`fire("groups", ${JSON.stringify(groups)})`);
    await wait(50);
    const after = await P.run(kinds);
    check(/^pin.*slot.*pin/.test(before) && after === before, "space for a file stays in place when a window changes", JSON.stringify({ before, after }));
    await P.run(`fire("files-leave", { paths: [], x: 0 })`);
    await wait(500);
    check(!(await P.run(kinds)).includes("slot"), "the space closes when the file goes away");
  }

  if (scheme === "dark") {
    // Empty side: the divider disappears.
    await P.run(`fire("groups", [])`);
    await wait(200);
    check(await P.run(`return document.getElementById("divider").hidden && document.querySelectorAll('.app[data-kind="run"]').length === 0`), "no running programs outside the pinned: divider hidden");
    await P.run(`fire("groups", ${JSON.stringify(groups)})`);
  }
  logs.push(P.log);
  await P.run(`fire("dock", { mode: "open", over: false })`);
}

// A program that updates itself runs from a folder with its version in the name, one level below its shortcut.
{
  const chat = { name: "Chat", target: "C:\\Desktop\\Chat.lnk", also: ["c:\\apps\\chat\\chat.exe", "c:\\apps\\chat\\*\\chat.exe"] };
  const open = (target) => ({ target, name: target, windows: [{ id: 9, title: "x" }], active: false });
  const P = await look("bar.html", { items: [chat], groups: [], look: dockedLook }, "bar", 1100, 200, "dark");
  logs.push(P.log);
  const icons = (target) => P.run(`fire("groups", ${JSON.stringify([open(target)])}); return [...document.querySelectorAll(".app")].map((n) => n.dataset.kind + (n.classList.contains("running") ? "+" : "")).join(" ")`);
  for (const right of ["C:\\Apps\\Chat\\Chat.exe", "C:\\Apps\\Chat\\app-1.2.3\\Chat.exe"]) check((await icons(right)) === "pin+", `one icon for the shortcut and ${right}`, await icons(right));
  for (const wrong of ["C:\\Apps\\Chat\\old\\Chat.exe", "C:\\Apps\\Chat\\app-1.2.3\\Update.exe", "C:\\Apps\\Chat\\app-1.2.3\\x\\Chat.exe"]) check((await icons(wrong)) === "pin run+", `another program: ${wrong}`, await icons(wrong));
}

// 3. Forty programs fit on the screen, in one row, without going below 24 px.
{
  const many = Array.from({ length: 40 }, (_, i) => ({ name: `Program ${i}`, target: `C:\\p${i}.exe`, also: [] }));
  const P = await look("bar.html", { items: many, groups: [], look: dockedLook }, "bar", 1920, 200, "dark");
  logs.push(P.log);
  // A real screen of this width: the headless default is 800 px wide. The items come again so the page measures it.
  await P.send("Emulation.setDeviceMetricsOverride", { width: 1920, height: 200, deviceScaleFactor: 1, mobile: false, screenWidth: 1920, screenHeight: 1080 });
  await P.run(`fire("items", ${JSON.stringify(many)}); ${open}`);
  await wait(200);
  const cells = await rects(P, ".app");
  const shelf = await P.run(`const r = document.getElementById("shelf").getBoundingClientRect(); return { w: r.width, icon: getComputedStyle(document.getElementById("shelf")).getPropertyValue("--icon") }`);
  const avail = await P.run(`return screen.availWidth`);
  check(cells.length === 40 && cells.every((c) => c.y === cells[0].y), "40 programs: all in one row", `${cells.length} icons`);
  check(shelf.w <= avail - 180, "40 programs: the shelf fits the screen", `${Math.round(shelf.w)} of ${avail - 180}`);
  check(parseFloat(shelf.icon) >= 24 && cells.every((c) => c.w >= 38 - 0.5), "40 programs: icons not below 24 px", shelf.icon);
  await P.shot("dock-forty-dark");
}

// 4. The dock in light colours.
{
  const P = await look("bar.html", { items: pins, groups, look: dockedLook }, "bar", 1100, 200, "light");
  logs.push(P.log);
  await P.run(open);
  await P.shot("dock-states-light-check");
}

// 5. Separators and the Recycle Bin, in both looks.
const gap = (n) => ({ name: "Separator", target: `dockyard:gap:${n}`, also: [] });
const [ga, gb] = [gap(1), gap(2)];
const targets = (list) => list.map(({ target }) => target);
const BIN = "shell:RecycleBinFolder";
/** The shelf on a screen 1920 px wide. `window.refusal` is what the program answers instead of taking the files. */
async function shelfOf({ docked, items, trash = { shown: true, full: false }, scheme = "dark", width = 1100 }) {
  const answers = { items, groups: docked ? groups.slice(2) : [], look: { style: style(docked ? "macos" : "dockyard"), docked }, trash_state: trash, trash_take: { made: [], undo: "Przeniesiono do Kosza: 1", stopped: false, skipped: false }, add_paths: [] };
  const P = await look("bar.html", answers, "bar", width, 200, scheme);
  await P.send("Emulation.setDeviceMetricsOverride", { width, height: 200, deviceScaleFactor: 1, mobile: false, screenWidth: 1920, screenHeight: 1080 });
  await P.send("Page.addScriptToEvaluateOnNewDocument", { source: `{ const { core } = window.__TAURI__, plain = core.invoke; core.invoke = async (name, args) => { const answer = await plain(name, args); if (name === "trash_take" && window.refusal) throw window.refusal; return answer; }; }` });
  await P.go(null, 600);
  await P.run(`${open}; window.row = () => [...document.querySelector("#items").children].filter((n) => n.offsetWidth).map((n) => n.dataset.target ?? (n.className === "slot open" ? "slot" : n.className.split(" ")[0]));
    window.said = () => { const l = document.getElementById("label"); return l.classList.contains("shown") ? l.textContent : ""; };
    window.files = (kind, x, y = 160, paths = ["C:\\\\a.txt"]) => fire("files-" + kind, { paths, x, y });`);
  logs.push(P.log);
  return P;
}
const row = (P) => P.run(`return row()`);
const away = async (P) => { await mouse(P, "mouseMoved", 5, 5); await P.run(`fire("dock", { mode: "open", over: false })`); await wait(450); };
const find = async (P, target) => (await P.run(`return [...document.querySelectorAll("[data-target]")].findIndex((n) => n.dataset.target === ${JSON.stringify(target)})`));
const middle = async (P, target) => center(P, "[data-target]", await find(P, target));
/** Presses at rest, moves through the points in small steps, and reports how many times the order changed on the way. */
async function pull(P, target, points, release = true) {
  const [x0, y0] = await middle(P, target);
  await mouse(P, "mouseMoved", x0, y0);
  await mouse(P, "mousePressed", x0, y0, "left", 1);
  await P.run(`window.turns = 0; window.watcher?.disconnect(); window.watcher = new MutationObserver((all) => (turns += all.filter((m) => m.addedNodes.length).length)); watcher.observe(document.querySelector("#items"), { childList: true })`);
  let [x, y] = [x0, y0];
  for (const [tx, ty] of points) {
    const steps = Math.max(4, Math.round(Math.abs(tx - x) / 6));
    for (let i = 1; i <= steps; i++) await mouse(P, "mouseMoved", x + ((tx - x) * i) / steps, y + ((ty - y) * i) / steps, "none", 1);
    [x, y] = [tx, ty];
  }
  await wait(230);
  if (release) { await mouse(P, "mouseReleased", x, y, "left", 0); await wait(300); }
  return P.run(`return turns`);
}

for (const docked of [true, false]) {
  const name = docked ? "dock" : "shelf";
  const five = docked ? pins : plain;
  const items = [five[0], five[1], ga, ...five.slice(2)];
  const tail = docked ? ["line", "D:\\Game.exe", "D:\\Music.exe"] : [];

  // The bin turned off and no separators: exactly the old places.
  const off = await shelfOf({ docked, items: five, trash: { shown: false, full: true }, width: docked ? 1100 : 1000 });
  const old = await rects(off, ".app");
  check(!(await row(off)).includes(BIN) && (docked || same(old.map((r) => r.x), [381, 429, 477, 525, 573])), `${name}, bin off: old places`, JSON.stringify(old.map((r) => r.x)));
  await off.run(`fire("trash", { shown: true, full: false })`); await wait(300);
  check(same((await row(off)).slice(-2), ["line", BIN]), `${name}: the bin appears when it is turned on`);
  await off.run(`fire("trash", { shown: false, full: false })`); await wait(300);
  check(same((await rects(off, ".app")).map((r) => r.x), old.map((r) => r.x)), `${name}: turned off again, the icons are back in their places`);

  const P = await shelfOf({ docked, items });
  check(same(await row(P), [...targets(items), ...tail, "line", BIN]), `${name}: the bin stands last, after its own line`, JSON.stringify(await row(P)));
  const asked = await calls(P, "icon");
  check(!asked.some(({ target }) => target === BIN || target.startsWith("dockyard:gap")), `${name}: no icon is looked for in Windows`);
  const line = (await rects(P, ".gap"))[0], rule = (await rects(P, ".gap .line"))[0];
  check(line.w === 9 && rule.w === 1 && rule.h === 28, `${name}: a separator is a thin line`, JSON.stringify([line.w, rule.w, rule.h]));
  await P.shot(`dock-bin-${name}-dark`);

  // Empty and full.
  const full = () => P.run(`return [document.querySelector(".trash").classList.contains("full"), getComputedStyle(document.querySelector(".papers")).opacity]`);
  const empty = await full();
  await P.run(`fire("trash", { shown: true, full: true })`); await wait(450);
  check(same([empty, await full()], [[false, "0"], [true, "1"]]), `${name}: papers show up when something is in the bin`);
  await P.shot(`dock-bin-${name}-full-dark`);

  // Clicks.
  await tap(P, `[data-target]`, await find(P, BIN));
  check((await last(P, "launch"))?.target === BIN && (await P.run(`return said()`)) === "Kosz", `${name}: a click opens the bin`, await P.run(`return said()`));
  await tap(P, `[data-target]`, await find(P, BIN), "right");
  check((await calls(P, "trash_menu")).length === 1 && !(await calls(P, "show_menu")).length, `${name}: a right click opens the bin's own menu`);
  await away(P);
  const before = (await calls(P, "launch")).length + (await calls(P, "click_app")).length;
  await tap(P, ".gap", 0);
  check((await calls(P, "launch")).length + (await calls(P, "click_app")).length === before && !(await P.run(`return said()`)), `${name}: a click on a separator does nothing and it has no label`);
  await tap(P, ".gap", 0, "right");
  check(same(await last(P, "show_menu"), { target: ga.target }), `${name}: a right click on a separator opens its menu`);
  await away(P);

  if (docked) {
    // Magnification: nothing overlaps, with the pointer anywhere, and every line stays in the middle of its space.
    const spots = await P.run(`const list = document.querySelector("#items").getBoundingClientRect(); return [list.left, list.right]`);
    let [worst, off, most] = [Infinity, 0, 0];
    for (let x = spots[0] + 8; x < spots[1]; x += 21) {
      await mouse(P, "mouseMoved", x, 165); await wait(260);
      const cells = await P.run(`return [...document.querySelector("#items").children].filter((n) => n.offsetWidth).map((n) => { const r = n.getBoundingClientRect(); return [r.left, r.right, !n.matches(".app")] })`);
      cells.slice(1).forEach((c, i) => (worst = Math.min(worst, c[0] - cells[i][1])));
      cells.forEach((c, i) => c[2] && (off = Math.max(off, Math.abs(c[0] - cells[i - 1][1] - (cells[i + 1][0] - c[1])))));
      most = Math.max(most, cells.at(-1)[1] - cells.at(-1)[0]);
      if (x > spots[0] + 110 && x < spots[0] + 132) await P.shot("dock-bin-zoom-dark");
    }
    check(worst > 1.4 && off < 0.6, "dock: magnified icons never touch a line, and lines stay between them", JSON.stringify([worst, off].map((n) => +n.toFixed(2))));
    check(most > 58 * 1.3, "dock: the bin grows like the other icons", `${Math.round(most)}`);
    await away(P);
  }

  // Moving a separator past two icons, then an icon past the separator. The order changes once for each, with no going back and forth.
  const at = async (target) => (await middle(P, target))[0];
  let turns = await pull(P, ga.target, [[(await at(five[3].target)) + 6, 160]]);
  check(same((await last(P, "reorder"))?.targets, targets([five[0], five[1], five[2], five[3], ga, ...five.slice(4)])) && turns <= 2, `${name}: a separator is moved by dragging`, `${turns} changes`);
  turns = await pull(P, five[3].target, [[(await at(ga.target)) + 2, 160]]);
  check(same((await last(P, "reorder"))?.targets, targets([five[0], five[1], five[2], ga, five[3], ...five.slice(4)])) && turns === 1, `${name}: an icon is moved past a separator`, `${turns} changes`);

  // Removing: up from the shelf.
  const [gx] = await middle(P, ga.target);
  await pull(P, ga.target, [[gx, 90]], false);
  check((await P.run(`return said()`)) === "Puść, żeby usunąć separator", `${name}: a separator pulled up says what will happen`, await P.run(`return said()`));
  await mouse(P, "mouseReleased", gx, 90, "left", 0); await wait(350);
  check(same((await last(P, "toggle_app"))?.item, { target: ga.target, name: "Separator" }), `${name}: a separator pulled up is removed`);

  // Adding: the program sends a new list.
  await P.run(`fire("items", ${JSON.stringify(five)})`); await wait(250);
  await P.run(`fire("items", ${JSON.stringify([...items, gb])})`); await wait(350);
  check(same(await row(P), [...targets([...items, gb]), ...tail, "line", BIN]), `${name}: a new separator stands at the end of the pinned icons`);
  await away(P);

  // An icon dropped on the bin only leaves the shelf.
  const opened = (await calls(P, "launch")).length;
  const [bx] = await middle(P, BIN);
  await pull(P, five[1].target, [[bx, 160]], false);
  const flips = await P.run(`window.leaves = 0; new MutationObserver((all) => (leaves += all.length)).observe(document.querySelector('[data-target=${JSON.stringify(JSON.stringify(five[1].target)).slice(1, -1)}]'), { attributes: true, attributeFilter: ["class"] }); return said()`);
  for (let i = 0; i < 8; i++) await mouse(P, "mouseMoved", bx + (i % 2), 160, "none", 1);
  check(flips === "Puść, żeby zdjąć z półki" && (await P.run(`return document.querySelectorAll(".taking").length === 1 && leaves <= 0`)), `${name}: an icon held over the bin says it only leaves the shelf`, flips);
  await P.shot(`dock-bin-${name}-icon-dark`);
  await mouse(P, "mouseReleased", bx, 160, "left", 0); await wait(350);
  check((await last(P, "toggle_app"))?.item.target === five[1].target && !(await calls(P, "trash_take")).length && (await calls(P, "launch")).length === opened, `${name}: an icon dropped on the bin is taken off, nothing is deleted or opened`);
  await P.run(`fire("items", ${JSON.stringify(items.filter((item) => item !== five[1]))})`); await wait(250);
  await P.run(`fire("items", ${JSON.stringify(items)})`); await wait(900); await away(P);

  // Files: all the way along the shelf, in small steps, and back. The bin takes over once and gives back once.
  const [left] = await middle(P, five[0].target), [right] = await middle(P, BIN);
  await P.run(`window.swaps = 0; new MutationObserver((all) => (swaps += all.length)).observe(document.querySelector('[data-kind="trash"]'), { attributes: true, attributeFilter: ["class"] }); files("enter", ${left})`);
  const sweep = (from, to) => P.run(`for (let i = 0; i <= 60; i++) { files("over", ${from} + ((${to}) - (${from})) * i / 60); await new Promise((r) => setTimeout(r, 12)); } await new Promise((r) => setTimeout(r, 300))`);
  await sweep(left, right);
  // The space for the icon has moved the bin to the right, so the hand goes a little further, and then holds still.
  const [there] = await middle(P, BIN), brink = there - 18;
  await sweep(right, brink);
  const [taken] = await rects(P, '[data-kind="trash"]');
  check(brink > taken.x && brink < taken.r, `${name}: the bin stays under the cursor when it takes over`, JSON.stringify([taken.x, brink, taken.r].map(Math.round)));
  await sweep(brink, there);
  for (let i = 0; i < 5; i++) await P.run(`files("over", ${there})`);
  const over = await P.run(`return { said: said(), row: row(), swaps }`);
  check(over.said === "Przenieś do Kosza" && !over.row.includes("slot") && over.swaps === 1, `${name}: files over the bin`, JSON.stringify(over));
  await P.shot(`dock-bin-${name}-files-dark`);
  await sweep(there, left);
  const back = await P.run(`return { said: said(), row: row(), swaps }`);
  check(!back.said && back.row.includes("slot") && back.swaps === 2, `${name}: files back over the icons get their space`, JSON.stringify(back));
  const [sx] = await middle(P, items[3].target);
  await P.run(`files("over", ${sx} - 40); files("drop", ${sx} - 40)`); await wait(350);
  const added = await last(P, "add_paths");
  check(added && added.index >= 2 && added.index <= 3 && !(await calls(P, "trash_take")).length, `${name}: files dropped beside the bin are pinned, and separators count`, JSON.stringify(added));

  await P.run(`files("enter", ${right}); files("over", ${right}); files("drop", ${right})`); await wait(300);
  check(same(await calls(P, "trash_take"), [{ paths: ["C:\\a.txt"] }]) && (await calls(P, "add_paths")).length === 1 && !(await P.run(`return said()`)), `${name}: files dropped on the bin go to the bin only`);
  // Far beside the shelf is never the bin.
  const edge = await P.run(`return document.getElementById("shelf").getBoundingClientRect().right`);
  await P.run(`files("enter", ${edge + 60}); files("drop", ${edge + 60})`); await wait(300);
  check((await calls(P, "trash_take")).length === 1 && (await calls(P, "add_paths")).length === 2, `${name}: files dropped far to the right are not deleted`);
  // The window that catches files reaches far above the shelf, so the column over the bin is not the bin.
  const [roof, floor] = await P.run(`const r = document.getElementById("shelf").getBoundingClientRect(); return [r.top, r.bottom]`);
  const eaten = [], outside = docked ? [roof - 100, roof - 40] : [roof - 100, roof - 40, floor + 25];
  for (const y of outside) { const before = (await calls(P, "trash_take")).length; await P.run(`files("enter", ${right}, ${y}); files("over", ${right}, ${y}); files("drop", ${right}, ${y})`); await wait(250); if ((await calls(P, "trash_take")).length > before) eaten.push(Math.round(y - roof)); }
  check(!eaten.length, `${name}: files dropped above or below the bin are not deleted`, eaten);
  const deep = await P.run(`files("enter", ${right}, ${floor - 4}); const on = document.querySelectorAll(".taking").length; files("leave", 0); return on`); await wait(300);
  check(deep === 1, `${name}: the whole height of the shelf over the bin counts`, deep);
  await P.run(`calls.splice(0, calls.length, ["trash_take", { paths: ["C:\\\\a.txt"] }])`);
  // The burst that comes after a drag from our own window: all events at once.
  await P.run(`files("enter", ${left}); files("over", ${right}); files("drop", ${right})`); await wait(300);
  check((await calls(P, "trash_take")).length === 2, `${name}: late events still find the bin`);
  await P.run(`window.refusal = "Na tym dysku nie ma Kosza, więc „a.txt” zniknęłoby na stałe. Nic nie zostało usunięte."; files("enter", ${right}); files("drop", ${right})`); await wait(300);
  check(await P.run(`return said() === refusal && document.getElementById("label").classList.contains("problem")`), `${name}: a refusal is shown over the shelf`, await P.run(`return said()`));
  check(await P.run(`const l = document.getElementById("label"), r = l.getBoundingClientRect(); return l.scrollHeight <= l.clientHeight && l.scrollWidth <= l.clientWidth && r.top >= 0`), `${name}: the whole refusal can be read`);
  await P.shot(`dock-bin-${name}-refused-dark`);
  await P.run(`files("enter", ${right})`); await wait(100);
  check((await P.run(`return said()`)) === "Przenieś do Kosza", `${name}: the next files replace the old refusal`);
  await P.run(`files("leave", 0)`); await wait(400);
  check(!(await P.run(`return said()`)) && !(await P.run(`return document.querySelectorAll(".taking, .slot, .dropping").length`)), `${name}: files taken away leave nothing behind`);

  // An empty shelf.
  const E = await shelfOf({ docked, items: [], trash: { shown: true, full: false } });
  await E.run(`fire("groups", [])`); await wait(200);
  const bare = async () => { const [h] = await rects(E, "#hint"), [b] = await rects(E, '[data-kind="trash"]'); return [h.w > 100 && h.r < b.x, Math.round(b.x)]; };
  const first = await bare();
  await E.shot(`dock-bin-${name}-empty-dark`);
  await E.run(`files("enter", ${first[1] + 20})`); await wait(300);
  const holding = [await bare(), await E.run(`return said()`)];
  check(first[0] && same(holding, [first, "Przenieś do Kosza"]), `${name}: an empty shelf has the hint and the bin beside it, and they stand still`, JSON.stringify([first, holding]));
  await E.run(`files("over", ${first[1] - 60})`); await wait(300);
  check(!(await E.run(`return said()`)), `${name}: beside the bin, on the hint, it is a new icon`);
  await E.run(`files("drop", ${first[1] - 60})`); await wait(200);
  check(same(await last(E, "add_paths"), { paths: ["C:\\a.txt"], index: 0 }) && !(await calls(E, "trash_take")).length, `${name}: the hint still works`);

  // All events at once again, on the way over another icon, with animations and without them.
  const Q = await shelfOf({ docked, items }); const [[from], [by], [to]] = [await middle(Q, items[0].target), await middle(Q, items[1].target), await middle(Q, BIN)];
  for (const [i, how] of ["on", "off"].entries()) {
    if (i) await Q.calm();
    await Q.run(`files("enter", ${from}); files("over", ${by}); files("over", ${to}); files("drop", ${to})`); await wait(500);
    check((await calls(Q, "trash_take")).length === i + 1 && !(await calls(Q, "add_paths")).length, `${name}: late events that cross an icon still find the bin, animations ${how}`);
  }

  // Many icons.
  const many = Array.from({ length: docked ? 36 : 40 }, (_, i) => ({ name: `Program ${i}`, target: `C:\\p${i}.exe`, also: [] }));
  many.splice(10, 0, ga); many.splice(20, 0, gb);
  const F = await shelfOf({ docked, items: many, width: 1920 });
  await wait(200);
  const all = await rects(F, "#items > *:not([hidden])"), [box] = await rects(F, "#shelf");
  if (docked) check(box.w <= 1920 - 180 && new Set(all.map((r) => r.b)).size <= 2 && all.at(-1).w >= 38, "dock: 38 programs, two separators and the bin fit in one row", `${Math.round(box.w)} px`);
  else {
    const [b] = await rects(F, '[data-kind="trash"]');
    await F.run(`files("enter", ${b.x + 20}, ${b.y - 30})`); const above = await F.run(`return said()`);
    await F.run(`files("over", ${b.x + 20}, ${b.y + 20})`); const on = await F.run(`return said()`);
    check(b.y > all[0].y && !above && on === "Przenieś do Kosza", "shelf in two rows: the icons above the bin are not the bin", JSON.stringify([above, on]));
  }

  const L = await shelfOf({ docked, items, trash: { shown: true, full: true }, scheme: "light" });
  await L.shot(`dock-bin-${name}-full-light`);
  await L.run(`fire("trash", { shown: true, full: false })`); await wait(400);
  await L.shot(`dock-bin-${name}-light`);
}

console.log(bad.length ? `BAD: ${bad.length} checks failed` : "all checks passed");
const errors = logs.flat().filter((line) => line && !line.includes("favicon") && !line.includes("404"));
console.log("errors", JSON.stringify(errors));
end();
