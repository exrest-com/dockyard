// Checks the shelf page (ui/bar.html) in both looks: today's shelf, and the macOS dock with running programs.
// Clicks and drags are real mouse events sent to the page, so they take the same path as the owner's mouse.
// Run it from the project folder with PREVIEW_PORT=9821.
import { look, end, style, sleep } from "./preview.mjs";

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
const dockedLook = { style: style("macos"), docked: true };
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

console.log(bad.length ? `BAD: ${bad.length} checks failed` : "all checks passed");
const errors = logs.flat().filter((line) => line && !line.includes("favicon") && !line.includes("404"));
console.log("errors", JSON.stringify(errors));
end();
