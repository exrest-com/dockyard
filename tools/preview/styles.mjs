// The Wygląd section: arranging the bar with the mouse and the keys, choosing, saving and removing styles, sliders and late answers. Screenshots are s-*.png.
// The mouse goes through the browser protocol, so the page gets the same events as from a person.
import { end } from "./preview.mjs"; import { centre, styles } from "./computer.mjs";
const nap = (ms) => new Promise((r) => setTimeout(r, ms));
const check = (name, good, seen) => console.log(good ? "ok  " : "BAD ", name, good || seen === undefined ? "" : JSON.stringify(seen));
const logs = [];
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/** Opens the section and adds shortcuts: positions on the preview, a real mouse, keys and the commands sent since the last question. */
async function open(options) {
  const P = await centre(undefined, options);
  P.pages = P.log; logs.push(P.log);
  await P.run(`window.piece = (name) => document.querySelector('[data-piece="' + name + '"]'); window.mark = 0;
    window.box = (node) => { const { x, y, width, height } = node.getBoundingClientRect(); return { x: x + width / 2, y: y + height / 2, left: x, right: x + width, width }; };
    window.press = (text, root = document) => [...root.querySelectorAll("button")].find((n) => n.offsetParent && n.textContent === text).click();`);
  P.mouse = (type, x, y, more = {}) => P.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1, ...more });
  P.hover = (x, y) => P.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y, button: "none", buttons: 0 });
  P.at = (name) => P.run(`return box(piece(${JSON.stringify(name)}))`);
  P.key = async (key, modifiers = 0) => { for (const type of ["keyDown", "keyUp"]) await P.send("Input.dispatchKeyEvent", { type, key, code: key, modifiers }); };
  /** Commands about styles since the last call, without plain questions about the state. */
  P.sent = () => P.run(`const list = calls.slice(mark).filter(([n]) => n.startsWith("styles_") && n !== "styles_state"); mark = calls.length; return list`);
  P.rig = () => P.run(`return styleRig`);
  P.grab = async (from, to, y = from.y) => { await P.hover(from.x, from.y); await P.mouse("mousePressed", from.x, from.y); for (let i = 1; i <= 6; i++) await P.mouse("mouseMoved", from.x + ((to - from.x) * i) / 6, from.y + ((y - from.y) * i) / 6); };
  P.drop = async (x, y) => { await P.mouse("mouseReleased", x, y); await nap(60); };
  /** The edge of a piece: it shows up only under the mouse. */
  P.brim = async (name, side) => { const { x, y } = await P.at(name); await P.hover(x, y); return P.run(`return box(piece("${name}").querySelector(".brim.${side}"))`); };
  P.k = (name) => P.run(`return Number(piece("${name}").style.getPropertyValue("--k")) * Number(document.getElementById("stage").style.zoom)`); // each part of the bar has its own scale, and the whole preview grows with the window
  P.text = (what) => P.run(`return document.querySelector(${JSON.stringify(what)}).textContent`);
  return P;
}
const bar = (style) => [style.bar.left, style.bar.center, style.bar.right];
/** One change with exactly this order, and nothing lost or doubled. */
function moved(name, sent, before, after) {
  const got = sent.length === 1 && sent[0][0] === "styles_change" ? bar(sent[0][1].style) : null;
  const whole = got && same(got.flat().sort(), bar(before).flat().sort());
  check(name, same(got, after) && whole && same({ ...sent[0][1].style, bar: 0 }, { ...before, bar: 0 }), sent.map(([n, a]) => [n, a.style && bar(a.style)]));
}

const [dock, mac] = styles().styles.map(({ style }) => style);
const P = await open();
await P.shot("s-dockyard");
check("nothing is sent on opening", !(await P.sent()).length);

{ // moving with the mouse
  const [weather, music] = [await P.at("weather"), await P.at("music")];
  await P.grab(weather, music.right - 6, weather.y - 26); await nap(250);
  check("nothing is sent while dragging", !(await P.sent()).length);
  const seen = await P.run(`const l = box(document.querySelector(".landing")), g = box(piece("weather")), m = box(piece("music")); return { ghost: g.x, landing: l.x, music: m.x, shown: getComputedStyle(document.querySelector(".landing")).opacity }`);
  check("the ghost follows the cursor, the others make room", Math.abs(seen.ghost - (music.right - 6)) < 3 && seen.music < music.x - 20 && seen.landing > seen.music && seen.shown === "1", seen);
  await P.shot("s-drag");
  await P.drop(music.right - 6, weather.y - 26);
  moved("weather lands right of music", await P.sent(), dock, [["music", "weather", "github", "limits", "openbot"], dock.bar.center, dock.bar.right]);
}
{ // to another area
  const before = (await P.rig()).style, [music, meters] = [await P.at("music"), await P.at("meters")];
  await nap(350);
  const from = await P.at("music"); const to = meters.right - from.width / 2; await P.grab(from, to); await P.shot("s-area"); await P.drop(to, music.y);
  moved("music goes from the left area to the right one", await P.sent(), before, [["weather", "github", "limits", "openbot"], dock.bar.center, ["meters", "music", "tray", "status", "notices", "clock", "desktop"]]);
  await nap(400);
  const [clock, start] = [await P.at("clock"), await P.at("start")], now = (await P.rig()).style;
  await P.grab(clock, start.left); await P.drop(start.left, clock.y); // the centre stays in the middle of the screen, so it makes room on both sides
  moved("the clock goes to the centre", await P.sent(), now, [["weather", "github", "limits", "openbot"], ["clock", ...dock.bar.center], ["meters", "music", "tray", "status", "notices", "desktop"]]);
  await nap(400);
}
{ // Escape, a click and a drag back to the same place
  const { x, y } = await P.at("github"); await P.grab({ x, y }, x + 300); await P.key("Escape"); await P.mouse("mouseMoved", x + 200, y); await P.drop(x + 200, y); await nap(350);
  const back = await P.at("github");
  check("Escape gives the piece back and sends nothing", !(await P.sent()).length && Math.abs(back.x - x) < 1, back);
  await P.mouse("mousePressed", x, y); await P.drop(x, y); await P.grab({ x, y }, x + 9); await P.drop(x + 9, y);
  check("a click and a drag to the same place change nothing in the style", !(await P.sent()).length);
  const flips = () => P.run(`return calls.filter(([n]) => n === "center_set").map(([, a]) => a.part + a.on).join()`);
  check("a click switches the part, a drag does not", (await flips()) === "githubfalse", await flips());
  await P.mouse("mousePressed", x, y); await P.drop(x, y); check("and the next click switches it back", (await flips()) === "githubfalse,githubtrue", await flips());
}
await P.run(`document.querySelector('.use[data-id="dockyard"]').click()`); await nap(500);
check("back to Dockyard", same((await P.sent()).map(([n, a]) => [n, a.id]), [["styles_use", "dockyard"]]) && same((await P.rig()).style, dock));

{ // widths
  const width = async (name, side, by) => {
    const k = await P.k(name), { x, y } = await P.brim(name, side), start = { music: 232, github: 300, limits: 190, openbot: 130 }[name];
    await P.grab({ x, y }, x + by); const label = await P.text(".size"); if (by > 0) await P.shot("s-width");
    await P.drop(x + by, y); const sent = await P.sent(); await nap(350);
    return { sent, label, want: start === undefined ? null : Math.round(start + ((side === "after" ? 1 : -1) * by) / k) };
  };
  const only = ({ sent }, name) => sent.length === 1 && sent[0][0] === "styles_change" && same(bar(sent[0][1].style), bar(dock)) ? sent[0][1].style.widths[name] : `${sent.length} sent`;
  const wider = await width("music", "after", 30); check("music gets wider by its right edge", only(wider, "music") === wider.want && wider.label === `${wider.want} px` && wider.want > 300, wider);
  const narrower = await width("github", "before", 25); check("GitHub gets narrower by its left edge", only(narrower, "github") === narrower.want && narrower.want < 240, narrower);
  const picture = await width("github", "after", -70); check("pulled in all the way it is only the picture", only(picture, "github") === 42 && picture.label.startsWith("42 px"), picture);
  await P.run(`fire("parts", { ...styleRig.parts, limits: true, openbot: true })`); await nap(400); // a widget that is switched off has no width to change
  const more = await width("limits", "after", 20); check("the limits get wider", only(more, "limits") === more.want && more.want > 215, more);
  const ring = await width("limits", "after", -90); check("and pulled in they are one ring", only(ring, "limits") === 42 && ring.label.startsWith("42 px"), ring);
  const bot = await width("openbot", "after", 20); check("OpenBot gets wider", only(bot, "openbot") === bot.want && bot.want > 180, bot);
  const face = await width("openbot", "after", -90); check("and pulled in it is only the picture", only(face, "openbot") === 42 && face.label.startsWith("42 px"), face);
  const weather = await width("weather", "after", 400); check("weather stops at 360", only(weather, "weather") === 360, weather);
  await P.shot("s-wide");
  { const { x, y } = await P.brim("music", "after"); await P.grab({ x, y }, x + 40); await P.key("Escape"); await P.drop(x + 40, y); check("Escape gives the width back", !(await P.sent()).length && (await P.rig()).style.widths.music === wider.want); }
  await nap(350);
  const { x, y } = await P.brim("music", "after");
  for (const clickCount of [1, 2]) { await P.mouse("mousePressed", x, y, { clickCount }); await P.mouse("mouseReleased", x, y, { clickCount }); } await nap(80);
  const reset = await P.sent(); check("a double click on the edge brings the automatic width back", only({ sent: reset }, "music") === null, reset);
}
await P.run(`document.querySelector('.use[data-id="dockyard"]').click()`); await nap(400); await P.sent();

{ // keys
  await P.run(`piece("weather").focus()`);
  await P.key("ArrowRight"); await nap(200); moved("the right arrow moves a piece", await P.sent(), dock, [["music", "weather", "github", "limits", "openbot"], dock.bar.center, dock.bar.right]);
  check("the piece keeps the focus", (await P.run(`return document.activeElement.dataset.piece`)) === "weather");
  for (let i = 0; i < 4; i++) { await P.key("ArrowRight"); await nap(200); }
  const list = await P.sent(); check("further on it enters the centre", list.length === 4 && same(bar(list[3][1].style), [["music", "github", "limits", "openbot"], ["weather", ...dock.bar.center], dock.bar.right]), list.map(([, a]) => bar(a.style)));
  for (let i = 0; i < 5; i++) { await P.key("ArrowLeft"); await nap(170); } await P.sent();
  await P.run(`piece("music").focus()`); await P.key("ArrowRight", 8); await nap(200); await P.shot("s-keys");
  const wide = await P.sent(); check("Shift and an arrow change the width", wide.length === 1 && wide[0][1].style.widths.music === 242 && same(bar(wide[0][1].style), bar(dock)), wide);
  for (let i = 0; i < 12; i++) await P.key("ArrowLeft", 8); await nap(400);
  const fast = await P.sent(); check("quick keys are sent rarely, the last one always", fast.length < 6 && fast.at(-1)[1].style.widths.music === (await P.rig()).style.widths.music && fast.at(-1)[1].style.widths.music === 42, fast.map(([, a]) => a.style.widths.music));
}

{ // saving, a note about changes, restoring
  check("the note says what was changed", (await P.text(".mend small")) === "Zmieniono styl Dockyard");
  await P.run(`press("Zapisz jako własny")`); await P.send("Input.insertText", { text: "Mój pasek" }); await P.shot("s-save"); await P.key("Escape");
  check("Escape closes the name field", await P.run(`return document.querySelector(".mend form").hidden`));
  await P.run(`press("Zapisz jako własny")`); await P.send("Input.insertText", { text: "Mój pasek" }); await P.run(`press("Zapisz")`); await nap(200);
  check("saved under the given name", same(await P.sent(), [["styles_save", { name: "Mój pasek" }]]));
  check("the new style is there and in use", await P.run(`return document.querySelector('.use[aria-pressed="true"]').dataset.id === "Mój pasek" && document.querySelector(".mend > div").hidden && document.querySelectorAll(".style").length === 4`));
  await P.shot("s-own");
  await P.run(`document.querySelector(".style .extra").click()`); await P.shot("s-remove"); await P.key("Escape"); check("Escape gives up removing", !(await P.sent()).length && await P.run(`return !document.querySelector(".asking")`));
  await P.run(`document.querySelector(".style .extra").click(); press("Usuń")`); await nap(200);
  check("removed after a confirmation, the look stays", same(await P.sent(), [["styles_remove", { id: "Mój pasek" }]]) && await P.run(`return document.querySelectorAll(".style").length === 3 && !document.querySelector(".mend > div").hidden`) && (await P.rig()).style.widths.music === 42);
  await P.run(`press("Przywróć")`); await nap(200); check("restoring", same(await P.sent(), [["styles_use", { id: "dockyard" }]]) && same((await P.rig()).style, dock));
}

{ // sliders, late answers, errors
  const slide = (values, gap) => P.run(`const r = document.querySelector('input[aria-label="Szkło"]'); for (const v of ${JSON.stringify(values)}) { r.value = v; r.dispatchEvent(new Event("input")); await new Promise((d) => setTimeout(d, ${gap})); }`);
  await slide(Array.from({ length: 40 }, (_, i) => 20 + i), 10); await nap(300);
  const calm = await P.sent(); check("a slider sends at most every 150 ms and the last value", calm.length >= 2 && calm.length <= 6 && calm.at(-1)[1].style.glass === 59, calm.map(([, a]) => a.style.glass));
  await P.run(`window.slow = { styles_change: 350 }`); await slide([30, 31], 10); await nap(200); await slide([80], 0); const seen = [];
  for (let i = 0; i < 6; i++) { await nap(150); seen.push(await P.run(`return document.querySelector('input[aria-label="Szkło"]').valueAsNumber`)); }
  check("a late answer does not undo a newer choice", seen.every((v) => v === 80) && (await P.rig()).style.glass === 80, seen); await P.sent();
  await P.run(`window.slow = {}; window.refuseStyles = "Nie udało się zapisać ustawień"`); await slide([10], 0); await nap(200);
  check("after an error the real state comes back", (await P.text("#note")) === "Nie udało się zapisać ustawień" && (await P.run(`return document.querySelector('input[aria-label="Szkło"]').valueAsNumber`)) === 80); await P.run(`window.refuseStyles = null`); await P.sent();
  const parts = () => P.run(`return [...document.querySelectorAll(".heading .chips button")].map((n) => n.textContent + (n.ariaPressed === "true" ? "*" : "")).join() + "|" + [...document.querySelectorAll("#page :is(.use, .swatch, .knob b)")].filter((n) => n.offsetParent && !n.matches(".swatch:not(:first-child)")).map((n) => n.className.split(" ")[0] || n.textContent).join()`);
  check("styles stand alone", (await parts()) === "Style*,Kolory i szkło,Układ|use,use,use", await parts());
  await P.run(`press("Kolory i szkło")`); await nap(150); check("colours and glass have their own part", (await parts()) === "Style,Kolory i szkło*,Układ|Akcent,swatch,Materiał,Szkło,Zaokrąglenia,Tło", await parts()); await P.shot("s-colours");
  check("a change can be saved from there", await P.run(`return [...document.querySelectorAll(".mend button")].some((n) => n.offsetParent && n.textContent === "Zapisz jako własny")`));
  await P.run(`press("Układ")`); await nap(150); await P.shot("s-layout");
  await P.run(`document.querySelector('.swatch[title="Zieleń"]').click(); press("U góry"); press("Jeden pas"); press("Na półce")`); await nap(300);
  const last = (await P.sent()).at(-1)[1].style; check("accent, edge, look and the dock", last.colors.dark.accent === "#7dcf9f" && last.colors.light.accent === "#1c7f49" && last.bar.edge === "top" && last.bar.look === "strip" && last.dock.apps, last);
  await P.run(`document.querySelector('input[aria-label="Powiększenie"]').value = 1.8; document.querySelector('input[aria-label="Powiększenie"]').dispatchEvent(new Event("input"))`); await nap(700); await P.shot("s-mixed");
  await P.run(`press("Na dole")`); await nap(300); check("with the bar at the bottom the programs are back on it", (await P.sent()).at(-1)[1].style.dock.apps === false && await P.run(`return piece("apps").parentNode.className === "bar" && !piece("apps").hidden`));
}

{ // one preview: the same size and the same mouse in every section
  const sizes = []; for (const n of [0, 1, 2]) sizes.push(await P.run(`document.querySelectorAll(".section")[${n}].click(); await new Promise((r) => setTimeout(r, 450)); const b = document.querySelector(".bar").getBoundingClientRect(), s = document.querySelector(".shelf").getBoundingClientRect(); return [b.y, b.height, s.y, s.height].map(Math.round).join()`));
  check("the bar and the shelf look the same in every section", new Set(sizes).size === 1, sizes);
  const before = (await P.rig()).style, [weather, music] = [await P.at("weather"), await P.at("music")]; await P.sent(); await P.grab(weather, music.right - 6); await P.drop(music.right - 6, weather.y);
  const list = await P.sent(); check("widgets are moved from the Widgety section too", list.length === 1 && !same(bar(list[0][1].style), bar(before)), list.map(([, a]) => bar(a.style)));
  await P.run(`piece("search").focus()`); await P.key("ArrowRight"); await nap(200); check("but the arrow keys only in Wygląd", !(await P.sent()).length);
  await P.run(`document.querySelectorAll(".section")[0].click(); press("Style")`); await nap(200);
}

{ // a file dropped into the folder, a broken one, the folder button
  await P.run(`styleRig.styles.push({ id: "leśny", own: true, style: { ...structuredClone(styleRig.styles[1].style), name: "Leśny", author: "Ola", about: "Zielony, z dokiem", colors: { dark: { accent: "#7dcf9f", tint: "#12201a" }, light: { accent: "#1c7f49", tint: "#eef6f0" } } } }); styleRig.broken = [{ file: "zepsuty.json", reason: "Plik nie jest poprawnym JSON-em (wiersz 3)." }]; dispatchEvent(new Event("focus")); await new Promise((r) => setTimeout(r, 200))`);
  check("a dropped file shows up when the window gets the focus", await P.run(`return [...document.querySelectorAll(".style b")].some((n) => n.textContent === "Leśny")`));
  check("a broken file is named with the reason", (await P.text(".flaws")) === "zepsuty.json Plik nie jest poprawnym JSON-em (wiersz 3)."); await P.shot("s-broken");
  await P.run(`document.querySelector(".folder").click()`); check("the folder button", same((await P.sent()).map(([n]) => n), ["styles_folder"]));
}

{ // macOS: programs in the dock, the piece itself stays in the style
  await P.run(`document.querySelector('.use[data-id="macos"]').click()`); await nap(700); await P.shot("s-macos"); await P.sent();
  check("the programs are in the dock, not on the bar", await P.run(`return piece("apps").closest(".shelf") !== null && !document.querySelector('.bar [data-piece="apps"]')`));
  const [from, to] = [await P.at("weather"), await P.at("github")]; await P.grab(from, to.x, from.y + 30); await nap(350); await P.mouse("mouseMoved", (await P.at("github")).right + 12, from.y + 30); /* the sides move aside from the empty centre */ await nap(350); const goal = ((await P.at("github")).right + (await P.at("limits")).left) / 2; await P.mouse("mouseMoved", goal, from.y + 30); await nap(250); await P.shot("s-macos-drag"); await P.drop(goal, from.y + 30);
  moved("dragging on the strip keeps the hidden piece", await P.sent(), mac, [["start", "title", "music", "github", "weather", "limits", "openbot"], mac.bar.center, mac.bar.right]); await nap(350);
  const clock = await P.at("clock"), middle = (await P.run(`return box(document.querySelector("#stage"))`)).x - 40; await P.grab(clock, middle); await P.drop(middle, clock.y);
  const list = await P.sent(); check("the empty centre takes a piece", list.length === 1 && same([...list[0][1].style.bar.center].sort(), ["apps", "clock"]) && list[0][1].style.bar.right.at(-1) === "notices", list.map(([, a]) => bar(a.style))); await nap(300);
  await P.run(`document.querySelectorAll(".section")[1].click()`); await nap(300); const switched = (key) => P.run(`return calls.filter(([n]) => n === "center_set").length`);
  for (const key of ["preview", "start"]) { await P.run(`document.querySelector('.bit[data-part="${key}"]').dispatchEvent(new PointerEvent("pointerenter"))`); await nap(350); await P.shot(`s-macos-${key}`); }
  const already = await switched(); await P.run(`piece("music").click()`); check("in the other sections a click switches a part", (await switched()) === already + 1 && !(await P.sent()).length);
}

{ // the style changed by someone else (the assistant) in the middle of a drag; the question about removing; the bar switched off
  const X = await open({}); const section = (n) => X.run(`document.querySelectorAll(".section")[${n}].click(); await new Promise((r) => setTimeout(r, 350))`);
  const outside = (n) => X.run(`Object.assign(styleRig, { base: styleRig.styles[${n}].id, style: structuredClone(styleRig.styles[${n}].style) }); fire("look", { style: structuredClone(styleRig.style), docked: ${n === 1} })`);
  const now = async () => [(await X.rig()).base, await X.run(`return document.querySelector("#stage").dataset.edge`)];
  const one = await X.at("github"); await X.grab(one, one.x + 300); await outside(1); await X.drop(one.x + 300, one.y); await nap(300);
  check("a drop does not undo a style chosen elsewhere", !(await X.sent()).length && same(await now(), ["macos", "top"]), await now());
  await outside(0); await nap(300); const two = await X.at("github"); await X.grab(two, two.x + 300); await outside(1); await X.key("Escape"); await X.drop(two.x + 300, two.y); await nap(300);
  await X.run(`const r = document.querySelector('input[aria-label="Zaokrąglenia"]'); r.value = 5; r.dispatchEvent(new Event("input"))`); await nap(300);
  const after = await X.sent(); check("after Escape the next change builds on the style chosen elsewhere", after.length === 1 && after[0][1].style.bar.edge === "top" && after[0][1].style.corners === 5, after);
  await X.run(`styleRig.styles.push({ id: "mój", own: true, style: { ...structuredClone(styleRig.styles[0].style), name: "Mój" } }); dispatchEvent(new Event("focus"))`); await nap(250);
  await X.run(`document.querySelector(".style .extra").click()`); await section(1); await X.run(`window.heard = 0; addEventListener("keydown", ({ key }) => key === "Escape" && (heard += 1))`); await X.key("Escape");
  check("an unanswered question about removing does not catch Escape elsewhere", await X.run(`return heard === 1 && !document.querySelector(".asking")`));
  await outside(0); await X.run(`[...document.querySelectorAll("#page .card")].find((n) => n.querySelector("b").textContent === "Pasek").click()`); await nap(300); await section(0); await X.sent();
  await X.run(`piece("weather").focus()`); await X.key("ArrowRight"); await nap(250);
  check("a bar that is switched off cannot be arranged with the keys", (await X.rig()).parts.bar === false && !(await X.sent()).length && !(await X.run(`return document.activeElement === piece("weather")`)));
}

const L = await open({ scheme: "light", look: styles({ base: "macos" }) }); await L.shot("s-light-macos");
await L.run(`document.querySelector('.use[data-id="dockyard"]').click()`); await nap(600); await L.sent(); const g = await L.at("github"), right = (await L.at("meters")).left - g.width / 2; await L.grab(g, right, g.y - 40); await nap(250); await L.shot("s-light"); await L.drop(right, g.y - 40);
moved("the light theme: GitHub goes right", await L.sent(), dock, [["weather", "music", "limits", "openbot"], dock.bar.center, ["github", ...dock.bar.right]]);
console.log(logs.flat().filter((l) => !l.includes("favicon")));
end();
