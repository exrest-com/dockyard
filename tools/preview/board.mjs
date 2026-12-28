// Arranging the bar in the Układ part of the Wygląd section: the board with three columns, the settings of the chosen piece, the three zones on the preview and the place of the dock. Screenshots are b-*.png.
// The mouse goes through the browser protocol, so the page gets the same events as from a person.
import { end } from "./preview.mjs"; import { all, centre, styles } from "./computer.mjs";
const nap = (ms) => new Promise((r) => setTimeout(r, ms)), same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const check = (name, good, seen) => { console.log(good ? "ok  " : "BAD ", name, good || seen === undefined ? "" : JSON.stringify(seen)); if (!good) process.exitCode = 1; };
const logs = [], [dock, mac] = styles().styles.map(({ style }) => style), AREAS = ["left", "center", "right"];

/** Opens the Układ part and adds a real mouse, keys and what was sent since the last question. */
async function open(base, options = {}) {
  const P = await centre(undefined, { look: styles({ base }), ...options });
  logs.push(P.log);
  await P.run(`window.mark = 0; window.box = (node) => { const { x, y, width, height } = node.getBoundingClientRect(); return { x: x + width / 2, y: y + height / 2, left: x, right: x + width, top: y, bottom: y + height, width, height }; };
    window.press = (text, root = document) => [...root.querySelectorAll("button")].find((n) => n.offsetParent && n.textContent === text).click();
    window.tune = (text) => press(text, document.querySelector(".tune")); window.chip = (name) => document.querySelector('[data-chip="' + name + '"]'); press("Układ")`);
  await nap(350);
  P.mouse = (type, x, y) => P.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
  P.box = (what) => P.run(`return box(document.querySelector(${JSON.stringify(what)}))`);
  P.chip = (name) => P.box(`[data-chip="${name}"]`);
  P.piece = (name) => P.box(`[data-piece="${name}"]`);
  P.key = async (key, modifiers = 0) => { for (const type of ["keyDown", "keyUp"]) await P.send("Input.dispatchKeyEvent", { type, key, code: key, modifiers, ...(type === "keyDown" && { Enter: { text: "\r" }, Tab: {} }[key]), windowsVirtualKeyCode: { Enter: 13, Tab: 9, Escape: 27, Delete: 46, ArrowLeft: 37, ArrowRight: 39 }[key] }); await nap(40); };
  P.grab = async (from, to) => { await P.mouse("mouseMoved", from.x, from.y); await P.mouse("mousePressed", from.x, from.y); for (let i = 1; i <= 6; i++) await P.mouse("mouseMoved", from.x + ((to.x - from.x) * i) / 6, from.y + ((to.y - from.y) * i) / 6); };
  P.drop = async ({ x, y }) => { await P.mouse("mouseReleased", x, y); await nap(90); };
  P.sent = () => P.run(`const list = calls.slice(mark).filter(([n]) => ["styles_change", "styles_use", "center_set"].includes(n)); mark = calls.length; return list.map(([n, a]) => n === "center_set" ? [a.part, a.on] : [n, a.style])`);
  P.style = () => P.run(`return styleRig.style`);
  P.board = () => P.run(`return Object.fromEntries([...document.querySelectorAll(".board [data-area]")].map((n) => [n.dataset.area, [...n.querySelectorAll(".chip")].map((c) => c.dataset.chip)]))`);
  /** What can be seen on the preview, by its places on the screen. */
  P.seen = () => P.run(`const b = [...document.querySelectorAll(".bar .bit:not([hidden], .ghost)")]; return b.sort((p, q) => box(p).x - box(q).x).map((n) => n.dataset.piece)`);
  P.agree = async (what) => { await nap(380); const [board, seen] = [await P.board(), await P.seen()]; check(`${what}: the board and the preview agree`, same(AREAS.flatMap((area) => board[area]), seen), { board, seen }); };
  await P.sent();
  return P;
}
const bar = (style) => AREAS.map((area) => style.bar[area]);

const P = await open("macos");
await P.shot("b-macos");
{ // the board says what stands where
  const board = await P.board();
  check("the board shows the three parts in order, without the programs, which are in the dock", same(board, { left: ["start", "title", "weather", "music", "github"], center: [], right: mac.bar.right, hidden: ["desktop", "limits", "openbot"] }), board);
  await P.agree("at first");
}
{ // the preview: an empty middle
  const from = await P.piece("clock"), stage = await P.box("#stage"), middle = { x: stage.x + 40, y: from.y + 8 };
  check("no zones before a drag", (await P.run(`return getComputedStyle(document.querySelector(".zone")).opacity`)) === "0");
  await P.grab(from, middle); await nap(400); await P.shot("b-zones");
  const zones = await P.run(`return [...document.querySelectorAll(".zone")].map((n) => ({ text: n.textContent, over: n.classList.contains("over"), shown: getComputedStyle(n).opacity > 0.5, ...box(n) }))`);
  check("three named zones, with the one under the pointer marked", same(zones.map(({ text, over, shown }) => [text, over, shown]), [["Z lewej", false, true], ["Na środku", true, true], ["Z prawej", false, true]]) && zones[1].width > 150 && Math.abs(zones[1].x - stage.x) < 2, zones);
  await P.drop(middle);
  const sent = await P.sent(); check("dropped near the middle, it goes to the middle", sent.length === 1 && same(bar(sent[0][1]), [mac.bar.left, [...sent[0][1].bar.center].sort(), mac.bar.right.slice(0, -1)]) && same([...sent[0][1].bar.center].sort(), ["apps", "clock"]), sent.map(([n, s]) => [n, s?.bar]));
  await nap(400); const clock = await P.piece("clock"); check("and it stands exactly in the middle of the screen", Math.abs(clock.x - stage.x) < 1, [clock.x, stage.x]);
  await P.agree("after the middle"); await P.shot("b-middle");
  const back = await P.piece("clock"); await P.grab(back, { x: stage.right - 20, y: back.y }); await P.drop({ x: stage.right - 20, y: back.y });
  check("and back to the right", same((await P.sent()).at(-1)[1].bar.right, mac.bar.right));
}
{ // the board: dragging
  const before = await P.style(), from = await P.chip("clock"), to = await P.box('[data-area="center"]');
  await P.grab(from, to); await nap(300); await P.shot("b-drag");
  check("nothing is sent while dragging, and the preview already shows it", !(await P.sent()).length && Math.abs((await P.piece("clock")).x - (await P.box("#stage")).x) < 1);
  await P.drop(to); let sent = await P.sent();
  check("a chip goes to another column", sent.length === 1 && sent[0][1].bar.center.includes("clock") && !sent[0][1].bar.right.includes("clock") && same({ ...sent[0][1], bar: 0 }, { ...before, bar: 0 }), sent);
  check("a drag does not choose it", !(await P.run(`return document.querySelector('.chip[aria-pressed="true"]')`)));
  await P.agree("after a drag");
  const [weather, music] = [await P.chip("weather"), await P.chip("music")];
  await P.grab(weather, { x: music.right - 4, y: music.y + 2 }); await P.drop({ x: music.right - 4, y: music.y + 2 }); sent = await P.sent();
  check("a chip moves within its column", sent.length === 1 && same(sent[0][1].bar.left.filter((n) => !["limits", "openbot"].includes(n)), ["start", "title", "music", "weather", "github"]), sent.map(([, s]) => s.bar));
  await nap(300); const same1 = await P.chip("github"); await P.grab(same1, { x: same1.x + 9, y: same1.y }); await P.drop({ x: same1.x + 9, y: same1.y }); check("a drag to the same place sends nothing", !(await P.sent()).length);
  const github = await P.chip("github"), right = await P.box('[data-area="right"]'), was = await P.board();
  await P.grab(github, right); await P.key("Escape"); await nap(300);
  check("Escape gives the chip back and does not close the window", same(await P.board(), was) && await P.run(`return !calls.some(([n]) => n === "close_popup") && !document.querySelector(".chip.ghost, .chip.slot, .board.moving")`)); await P.drop(right);
  check("and nothing was sent", !(await P.sent()).length); await P.agree("after Escape");
}
{ // hiding and showing
  const tray = await P.box('[data-area="hidden"]');
  await P.grab(await P.chip("github"), tray); await nap(200); await P.shot("b-hide"); await P.drop(tray);
  check("dropped in Hidden, a widget is switched off", same(await P.sent(), [["github", false]]) && (await P.board()).hidden.includes("github")); await P.agree("after hiding");
  await P.grab(await P.chip("title"), await P.box('[data-area="hidden"]')); await P.drop(await P.box('[data-area="hidden"]')); let sent = await P.sent();
  check("a piece without a switch leaves the style", sent.length === 1 && !bar(sent[0][1]).flat().includes("title") && (await P.board()).hidden.includes("title"), sent);
  await P.grab(await P.chip("search"), await P.box('[data-area="hidden"]')); check("a piece that cannot be hidden is not taken", await P.run(`return document.querySelector(".board").classList.contains("firm") && !chip("search").closest('[data-area="hidden"]')`)); await P.drop(await P.box('[data-area="hidden"]')); check("and stays where it was", !(await P.sent()).length);
  await P.grab(await P.chip("github"), await P.box('[data-area="center"]')); await P.drop(await P.box('[data-area="center"]')); sent = await P.sent();
  check("dragged out of Hidden, it is switched on and stands there", sent.some((one) => same(one, ["github", true])) && (await P.style()).bar.center.includes("github"), sent); await P.agree("after showing");
  await P.run(`chip("title").click(); tune("Pokaż")`); await nap(100); check("Show puts the name back next to Start", same((await P.sent())[0][1].bar.left.slice(0, 2), ["start", "title"]));
}
{ // choosing a chip and its settings
  await P.run(`chip("title").click(); chip("weather").click()`); await nap(150);
  const row = () => P.run(`return { name: document.querySelector(".tune").ariaLabel, on: [...document.querySelectorAll(".tune [aria-pressed=true]")].map((n) => n.textContent), wide: document.querySelector(".wide").checkVisibility(), bare: [...document.querySelectorAll(".wide .quiet")].filter((n) => n.checkVisibility()).map((n) => n.textContent), away: [...document.querySelectorAll(".away")].filter((n) => n.checkVisibility()).map((n) => n.textContent).join(), px: document.querySelector(".tune output").textContent, picked: [...document.querySelectorAll(".bit.picked")].map((n) => n.dataset.piece).join() }`);
  let now = await row(); check("the chosen piece has its settings and is marked on the preview", now.name === "Pogoda" && same(now.on, ["Z lewej", "Dopasuj"]) && now.wide && same(now.bare, ["Dopasuj"]) && now.away === "Schowaj" && now.picked === "weather", now);
  await P.run(`tune("Na środku")`); await nap(100); now = await row(); check("In the middle", (await P.sent()).at(-1)[1].bar.center.includes("weather") && now.on[0] === "Na środku"); await P.agree("after In the middle");
  await P.run(`document.querySelector('.tune [title="Wcześniej"]').click()`); await nap(100); let list = (await P.board()).center; check("Earlier moves it by one", list.at(-2) === "weather", list); await P.sent();
  await P.run(`chip("music").click(); const r = document.querySelector(".tune input"); for (const v of [260, 290, 320]) { r.value = v; r.dispatchEvent(new Event("input")); }`); await nap(300); now = await row();
  check("the slider changes the width", (await P.sent()).at(-1)[1].widths.music === 320 && now.px === "320 px" && same(now.on, ["Z lewej"]) && now.away === "Schowaj", now); await P.shot("b-width");
  await P.run(`tune("Sam obrazek")`); await nap(200); check("only the picture", (await P.sent()).at(-1)[1].widths.music === 42 && same((await row()).on, ["Z lewej", "Sam obrazek"]));
  await P.run(`tune("Dopasuj")`); await nap(200); check("Fit gives the automatic width back", (await P.sent()).at(-1)[1].widths.music === null && same((await row()).on, ["Z lewej", "Dopasuj"]));
  await P.run(`tune("Schowaj")`); await nap(200); now = await row(); check("Hide in the row", same(await P.sent(), [["music", false]]) && now.away === "Pokaż" && !now.wide, now);
  await P.run(`tune("Pokaż")`); await nap(200); check("and Show", same(await P.sent(), [["music", true]]));
  await P.run(`chip("clock").click()`); now = await row(); check("the clock cannot be hidden and has no width", now.away === "" && !now.wide, now);
  await P.run(`chip("assistant").click()`); now = await row(); check("the assistant is turned off, not only hidden", now.away === "Wyłącz", now); await P.run(`chip("assistant").click()`);
}
{ // only the keyboard
  await P.run(`document.querySelector('.chip').focus()`); await P.key("Tab"); const name = await P.run(`return document.activeElement.dataset.chip`);
  check("Tab goes from chip to chip", name === "title", name);
  await P.sent(); await P.key("ArrowRight"); await nap(200); check("an arrow moves the piece and it keeps the focus", (await P.board()).left.indexOf("title") === 2 && (await P.run(`return document.activeElement.dataset.chip`)) === "title" && (await P.sent()).length === 1, await P.board());
  await P.key("Enter"); await P.key("Tab"); check("after choosing, Tab goes to the settings", (await P.run(`return document.activeElement.textContent`)) === "Z lewej"); await P.shot("b-keys");
  await P.key("Tab"); await P.key("Enter"); await nap(200); check("Enter on In the middle moves it", (await P.board()).center.includes("title"));
  await P.key("Tab", 8); await P.key("Tab", 8); check("Shift and Tab go back to the chip", (await P.run(`return document.activeElement.dataset.chip`)) === "title", await P.run(`return document.activeElement.outerHTML.slice(0, 120)`));
  await P.key("Delete"); await nap(200); check("Delete hides it and the focus stays", (await P.board()).hidden.includes("title") && (await P.run(`return document.activeElement.dataset.chip`)) === "title");
  await P.run(`chip("assistant").focus()`); await P.key("Delete"); await nap(200); check("Delete does not turn the assistant off", !(await P.board()).hidden.includes("assistant"), await P.board());
  await P.run(`chip("weather").focus()`); await P.sent(); await P.key("ArrowRight", 8); await nap(250); const wide = (await P.sent()).at(-1)?.[1].widths.weather; check("Shift and an arrow change the width", wide > 64, wide); await P.agree("after the keys");
}
{ // changes made by someone else
  await P.run(`Object.assign(styleRig, { base: "dockyard", style: structuredClone(styleRig.styles[0].style) }); fire("look", { style: structuredClone(styleRig.style), docked: false })`); await nap(250);
  const board = await P.board(); check("a style chosen elsewhere shows on the board", same(board.right, dock.bar.right) && same(board.center, dock.bar.center) && board.hidden.includes("title"), board); await P.agree("after an outside change");
  await P.sent(); const to = await P.box('[data-area="right"]'); await P.grab(await P.chip("music"), to); await P.run(`Object.assign(styleRig, { base: "macos", style: structuredClone(styleRig.styles[1].style) }); fire("look", { style: structuredClone(styleRig.style), docked: true })`); await P.drop(to); await nap(250);
  check("a drop does not undo a style chosen elsewhere", !(await P.sent()).length && same((await P.style()).bar, mac.bar)); await P.agree("after a drop that came too late");
  await P.run(`fire("parts", { ...styleRig.parts, limits: true })`); check("a switch from elsewhere shows on the board", (await P.board()).left.includes("limits"));
  await P.run(`fire("parts", { ...styleRig.parts, bar: false })`); check("with the bar switched off there is no board", !(await P.run(`return document.querySelector(".board").checkVisibility()`))); await P.run(`fire("parts", { ...styleRig.parts, limits: false })`);
}
{ // the place of the dock
  const knob = `[...document.querySelectorAll(".knob")].find((n) => n.firstChild.textContent === "Dok")`, shelf = () => P.run(`return { ...box(document.querySelector(".shelf")), on: [...${knob}.querySelectorAll("[aria-pressed=true]")].map((n) => n.textContent).join() }`), stage = await P.box("#stage");
  await P.run(`${knob}.scrollIntoView({ block: "center" })`); await P.sent();
  for (const [text, side] of [["Z lewej", "left"], ["Z prawej", "right"]]) {
    await P.run(`press("${text}", ${knob})`); await nap(600); const now = await shelf(), under = (await P.box(".bar")).bottom;
    check(`the dock ${side}: saved and drawn upright at that edge`, (await P.sent()).at(-1)[1].dock.side === side && now.on === text && now.height > now.width * 3 && now.top > under && now.bottom < stage.bottom && Math.abs(side === "left" ? now.left - stage.left : stage.right - now.right) < 12 && Math.abs(now.y - (under + stage.bottom) / 2) < 3, now);
    await P.shot(`b-dock-${side}`);
  }
  await P.run(`press("Na pasku")`); await nap(300); check("a plain shelf has no other place than the bottom", (await P.sent()).at(-1)[1].dock.side === "bottom" && await P.run(`return ${knob}.hidden`)); await P.run(`press("Na półce")`); await nap(300); check("and the dock starts at the bottom again", (await shelf()).on === "Na dole");
  await P.run(`press("Z prawej", ${knob})`); await nap(200); await P.run(`press("Zapisz jako własny")`); await P.send("Input.insertText", { text: "Z boku" }); await P.run(`press("Zapisz"); await new Promise((r) => setTimeout(r, 200)); press("Style")`); await nap(300); await P.shot("b-thumbs");
}
await P.close();

/** What is cut off or sticks out on the board. */
const wrong = `const out = [], b = document.querySelector(".board").getBoundingClientRect(), page = document.querySelector("#page"); if (page.scrollWidth > page.clientWidth) out.push("the page scrolls sideways");
  for (const n of document.querySelectorAll(".board :is(.chip, .chip span, .column, .tray, .tune > *, button, small)")) if (n.checkVisibility()) { const r = n.getBoundingClientRect(); if (n.scrollWidth > n.clientWidth + 1 && !n.matches(".tune > div, span:empty")) out.push("cut off: " + n.textContent); if (r.right > b.right + 1 || r.left < b.left - 1) out.push("sticks out: " + n.textContent); } return out`;
for (const [name, base, scheme, width, height] of [["light", "dockyard", "light"], ["light-mac", "macos", "light"], ["dark", "dockyard", "dark"], ["big", "dockyard", "dark", 1500, 960], ["big-mac", "macos", "light", 1500, 960], ["small", "macos", "dark", 760, 640]]) {
  const Q = await centre(undefined, { scheme, look: styles({ base }), parts: { ...all, limits: true, openbot: true } }); logs.push(Q.log);
  if (width) {
    await Q.send("Page.addScriptToEvaluateOnNewDocument", { source: `__TAURI_INTERNALS__.metadata.currentWindow.label = "center-window"` });
    await Q.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false }); await Q.go(null, 700);
  }
  await Q.run(`[...document.querySelectorAll("button")].find((n) => n.textContent === "Układ").click(); document.querySelector('[data-chip="music"]').click()`); await nap(450);
  const out = await Q.run(wrong); check(`${name}: nothing cut off on the board`, !out.length, out); await Q.shot(`b-${name}`); await Q.close();
}
console.log(logs.flat().filter((l) => !l.includes("favicon")));
end();
