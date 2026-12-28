// Dockyard Center as an ordinary large window: both looks, three sizes, the buttons in its title bar and what differs from the pop-up.
import { end, sleep } from "./preview.mjs";
import { centre, fans, machine, seen, styles } from "./computer.mjs";

const NAMES = ["look", "overlays", "widgets", "links", "fans", "assistant", "program"];
const SIZES = [[760, 520], [1180, 800], [1920, 1040]];
const ok = (what, fine, seen = "") => {
  console.log(fine ? "ok " : "BAD", what, typeof seen === "string" ? seen : JSON.stringify(seen));
  if (!fine) process.exitCode = 1;
};
const size = (P, width, height) => P.send("Emulation.setDeviceMetricsOverride", { width, height, screenWidth: 2560, screenHeight: 1440, deviceScaleFactor: 1, mobile: false });
const said = (P, name) => P.run(`return calls.filter(([one]) => one === "${name}").map(([, args]) => args)`);
const mouse = (P, type, x, y) => P.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });

/** The same page and the same fake as in the pop-up; only the label of the window differs. */
async function open(base, scheme, section = 0, note = {}) {
  const rig = fans({ machine: machine({ on: true, status: "works", ...seen }) });
  const P = await centre(rig, { scheme, look: styles({ base }), more: { own_spot: { monitor: [0, 0], x: 300, y: 200, width: 2560, height: 1440 }, center_maximized: false, left_note: { section, ...note } } });
  await P.send("Page.addScriptToEvaluateOnNewDocument", { source: `__TAURI_INTERNALS__.metadata.currentWindow.label = "center-window";
    window.full = false; { const { core } = __TAURI__, rest = core.invoke; core.invoke = async (name, args) => { const was = await rest(name, args); return name === "center_maximized" ? window.full : was; }; }
    window.unseen = false; Object.defineProperty(document, "hidden", { get: () => window.unseen });` });
  await size(P, 1180, 800);
  P.log.length = 0;
  await P.go(null, 800);
  await P.run(`for (let i = 0; i < 60 && !document.querySelector("#frame button")?.offsetWidth; i++) await new Promise((r) => setTimeout(r, 50))`); // a busy computer shows the page later
  return P;
}

/** What sticks out of the window or of the page, what is cut off, and what lies on something else. */
const wrong = `
  const shown = (node) => node.checkVisibility({ visibilityProperty: true, opacityProperty: true });
  const box = (node) => node.getBoundingClientRect(), name = (node) => node.id || node.className?.baseVal || node.className || node.tagName;
  const out = [], page = document.getElementById("page"), { left, right } = box(document.querySelector(".page"));
  if (document.documentElement.scrollWidth > innerWidth || document.documentElement.scrollHeight > innerHeight) out.push("the window scrolls");
  if (page.scrollWidth > page.clientWidth) out.push("the page scrolls sideways");
  for (const node of page.querySelectorAll(".page *")) if (shown(node) && !node.closest(".thumb, svg, .monitor") && (box(node).left < left - 1 || box(node).right > right + 1)) out.push("sticks out: " + name(node));
  for (const node of document.querySelectorAll(".card b, .card small, h2, .section, nav h1, #caption, .page button, .reading small, .reading span, .tile :is(b, small, span), .spot :is(dt, dd), .entry input")) if (shown(node) && node.scrollWidth > node.clientWidth + 1 && node.clientWidth && getComputedStyle(node).display !== "inline") out.push("cut off: " + node.textContent.trim());
  const cross = (a, b) => { const [p, q] = [box(a), box(b)]; return p.left < q.right - 1 && q.left < p.right - 1 && p.top < q.bottom - 1 && q.top < p.bottom - 1; };
  const parts = [...document.querySelectorAll("#frame button, #title, nav h1, .section, #stage, #page")].filter(shown);
  parts.forEach((a, i) => parts.slice(i + 1).forEach((b) => cross(a, b) && out.push(name(a) + " lies on " + name(b))));
  const cards = [...page.querySelectorAll(".card, .group > h2, .reading, .tile, .spots, .curve, .numbers, .heard, .fan > .about")].filter(shown);
  cards.forEach((a, i) => cards.slice(i + 1).forEach((b) => !a.contains(b) && !b.contains(a) && cross(a, b) && out.push("on each other: " + name(a) + ", " + name(b))));
  return out;`;

for (const [base, scheme] of [["dockyard", "dark"], ["dockyard", "light"], ["macos", "dark"], ["macos", "light"]]) {
  const P = await open(base, scheme);
  const told = [];
  for (const [w, h] of scheme === "light" ? SIZES.slice(1, 2) : SIZES) { // colours do not move anything
    await size(P, w, h);
    await sleep(150);
    for (const [i, name] of NAMES.entries()) {
      await P.run(`document.querySelectorAll(".section")[${i}].click()`);
      await sleep(330); // the page comes in for 280 ms
      for (const one of await P.run(wrong)) told.push(`${w} ${name}: ${one}`);
      await P.shot(`cw-${base}-${scheme}-${w}-${name}`);
    }
    // A header has the most on its page: two extra buttons, a hint and eight sensors.
    await P.run(`[...document.querySelectorAll(".section")].find((n) => n.textContent === "Wentylatory").click(); [...document.querySelectorAll("button.tile")].find((n) => n.textContent.startsWith("Obudowa 3")).click()`);
    await sleep(330);
    for (const one of await P.run(wrong)) told.push(`${w} one fan: ${one}`);
    if (!(await P.run(`return document.querySelector(".curve").getBoundingClientRect().bottom <= innerHeight`))) told.push(`${w} one fan: the chart does not fit`);
    await P.shot(`cw-${base}-${scheme}-${w}-fan`);
  }
  ok(`${base}, ${scheme}: nothing cut off or overlapping`, !told.length, told.slice(0, 12));
  ok(`${base}, ${scheme}: no errors`, !P.log.length, P.log);
}

// The menu is the same one as in the pop-up. Only the room above the logo differs, where macOS has its lights, and the header is what the window is dragged by.
const menu = `const nav = document.querySelector("nav"), at = nav.getBoundingClientRect(), all = [...document.querySelectorAll(".section")], first = all[0].getBoundingClientRect().top;
  const css = (node, pseudo) => { const now = getComputedStyle(node, pseudo); return Object.fromEntries([...now].filter((key) => !/^--|app-region|window-drag/.test(key)).map((key) => [key, now.getPropertyValue(key)])); };
  const seen = { h1: css(nav.querySelector("h1")), logo: css(nav.querySelector("header > :first-child")), sections: css(document.getElementById("sections")), current: css(all[2]), mark: css(all[2], "::before"), icon: css(all[2].querySelector("svg")), other: css(all[3]), "other icon": css(all[3].querySelector("svg")) };
  const place = (node) => { const r = node.getBoundingClientRect(); return [r.left - at.left, r.top - first, r.width, r.height].map((n) => Math.round(n * 10) / 10).join(); };
  const { backgroundColor, backgroundImage, borderRight, paddingLeft, paddingRight } = getComputedStyle(nav);
  return { seen, nav: { width: at.width, backgroundColor, backgroundImage, borderRight, paddingLeft, paddingRight }, places: all.map((node) => [node, node.querySelector("svg")].map(place).join(" ")), h1: Math.round(nav.querySelector("h1").getBoundingClientRect().left - at.left), names: all.map((node) => node.textContent) };`;
for (const base of ["dockyard", "macos"]) for (const scheme of ["dark", "light"]) {
  const small = await centre(undefined, { scheme, look: styles({ base }) }), big = await open(base, scheme, 2);
  await small.run(`document.querySelectorAll(".section")[2].click()`);
  await sleep(500);
  const [a, b] = [await small.run(menu), await big.run(menu)];
  const differs = Object.keys(a.seen).flatMap((part) => Object.keys(a.seen[part]).filter((key) => a.seen[part][key] !== b.seen[part][key]).map((key) => `${part} ${key}: ${a.seen[part][key]} / ${b.seen[part][key]}`));
  for (const key of ["nav", "places", "h1", "names"]) if (JSON.stringify(a[key]) !== JSON.stringify(b[key])) differs.push(`${key}: ${JSON.stringify(a[key])} / ${JSON.stringify(b[key])}`);
  ok(`${base}, ${scheme}: the same menu as in the pop-up`, !differs.length && a.names.length === 7, differs.slice(0, 12));
}

const P = await open("macos", "dark", 4);
ok("opens on the section from the pop-up", (await P.run(`return document.getElementById("title").textContent`)) === "Wentylatory");
await P.run(`fire("center-section", 2)`);
ok("an open window moves to the section asked for", (await P.run(`return document.getElementById("title").textContent`)) === "Widgety");

const order = `return [...document.querySelectorAll("#frame button")].map((node) => [node.dataset.button, Math.round(node.getBoundingClientRect().x)])`;
const lights = await P.run(order);
ok("macOS: lights on the left", lights.map(([name]) => name).join() === "close,minimize,maximize" && lights.every(([, x]) => x < 80), lights);
await P.run(`document.documentElement.classList.remove("idle")`);
await sleep(300);
await P.shot("cw-lights", { x: 0, y: 0, width: 240, height: 130, scale: 3 });
for (const name of ["minimize", "maximize", "close"]) await P.run(`document.querySelector('[data-button="${name}"]').click()`);
ok("the buttons send their commands", (await said(P, "center_button")).map(({ button }) => button).join() === "minimize,maximize,close", await said(P, "center_button"));
const drag = await P.run(`return ["#top", "#frame button", "nav > header"].map((one) => getComputedStyle(document.querySelector(one)).getPropertyValue("app-region"))`);
ok("the top drags the window, the buttons do not", drag.join() === "drag,no-drag,drag", drag);
await P.run(`window.full = true; dispatchEvent(new Event("resize"))`);
await sleep(250);
ok("knows it is maximised", await P.run(`return document.documentElement.classList.contains("full") && document.querySelector('[data-button="maximize"]').title === "Przywróć rozmiar"`));
await P.run(`dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`);
ok("Escape does not close it", !(await said(P, "close_popup")).length);

// The fans are asked about only while somebody can see them.
const asks = async (act) => { const before = (await said(P, "fans_state")).length; await P.run(act); await sleep(2600); return (await said(P, "fans_state")).length - before; };
const see = (on) => `window.unseen = ${!on}; document.dispatchEvent(new Event("visibilitychange"))`;
const counts = { watched: await asks(`${see(true)}; fire("center-section", 4)`), hidden: await asks(see(false)), back: await asks(see(true)), elsewhere: await asks(`fire("center-section", 2)`) };
ok("asks about the fans only when they are seen", counts.watched > 1 && !counts.hidden && counts.back > 1 && !counts.elsewhere, counts);

// What happens in the pop-up reaches the window.
await P.run(`const now = await __TAURI__.core.invoke("center_state"); fire("parts", { ...now, weather: false })`);
ok("a switch from the pop-up is seen here", (await P.run(`return [...document.querySelectorAll(".page [role=switch]")].filter((node) => node.ariaChecked === "false" || node.checked === false).length`)) > 0);

// The preview keeps up with the window, and a drag follows the pointer although the preview is scaled.
const stage = `const s = document.getElementById("stage"), a = s.getBoundingClientRect(), clock = document.getElementById("time").getBoundingClientRect(); return { width: Math.round(a.width), height: Math.round(a.height), room: s.parentNode.clientWidth - 2 * parseFloat(getComputedStyle(s.parentNode).paddingLeft), inside: clock.right <= a.right && clock.left > a.left + a.width * .7 }`;
const grown = [];
for (const [w, h] of SIZES) { await size(P, w, h); await sleep(400); grown.push(await P.run(stage)); }
ok("the preview is laid out again after a resize", grown.every(({ width, room, inside }) => Math.abs(width - room) < 2 && inside) && grown[0].width < grown[1].width && grown[1].width < grown[2].width, grown);
await P.run(`fire("center-section", 0); dispatchEvent(new Event("focus"))`); // the first press would bring the focus, and with it the real switches
await sleep(400);
const where = `const r = document.querySelector('#stage [data-piece="music"]')?.getBoundingClientRect(); return r && { x: r.x + r.width / 2, y: r.y + r.height / 2 }`;
const from = await P.run(where);
await mouse(P, "mousePressed", from.x, from.y);
for (let i = 1; i <= 10; i++) await mouse(P, "mouseMoved", from.x + i * 12, from.y + i * 6);
await sleep(300);
const to = await P.run(where);
await P.shot("cw-drag");
await mouse(P, "mouseReleased", from.x + 120, from.y + 60);
ok("a dragged widget stays under the pointer", Math.abs(to.x - from.x - 120) < 6 && Math.abs(to.y - from.y - 60) < 6, { x: to.x - from.x, y: to.y - from.y });
ok("no errors", !P.log.length, P.log);

// The wallpaper behind the glass stays in line with the desktop, also while the window moves.
{
  const behind = `getComputedStyle(document.body).backgroundPosition.split(", ")[1] + " " + getComputedStyle(document.body).backgroundSize.split(", ")[1]`;
  ok("the wallpaper lines up with the desktop", (await P.run(`return ${behind}`)) === "-300px -200px 2560px 1440px", await P.run(`return ${behind}`));
  const moved = await P.run(`const asked = () => calls.filter(([n]) => n === "own_spot").length, was = asked(), seen = [];
    for (const x of [340, 420, 2400]) { fire("own-spot", { monitor: [0, 0], x, y: 260, width: 2560, height: 1440 }); seen.push(${behind}); }
    const during = asked() - was; await new Promise((r) => setTimeout(r, 250)); return { seen, during, after: asked() - was, end: ${behind} }`);
  // At the edge of the screen the picture holds on to the edge of the window, 1920 px wide here: 2560 - 1920.
  ok("it moves together with the window", moved.seen.join() === "-340px -260px 2560px 1440px,-420px -260px 2560px 1440px,-640px -260px 2560px 1440px" && moved.during === 0, moved);
  const painted = await P.run(`const asked = () => calls.filter(([n]) => n === "backdrop").length, was = asked(), wall = () => getComputedStyle(document.documentElement).getPropertyValue("--wall-size"), seen = [];
    for (const [monitor, width, height] of [[[0, 0], 2560, 1440], [[2560, 0], 1920, 1200]]) { fire("own-spot", { monitor, x: 300, y: 200, width, height }); await new Promise((r) => setTimeout(r, 80)); seen.push(asked() - was + " " + wall()); } return seen`);
  ok("another monitor brings its own wallpaper", painted[0].startsWith("0 ") && painted[1] === "1 1920px 1200px", painted);
  ok("and where the window stopped is checked once", moved.after === 1 && moved.end === "-300px -200px 2560px 1440px", moved);
}

const D = await open("dockyard", "dark", 1);
const plain = await D.run(order);
ok("Dockyard: buttons on the right", plain.map(([name]) => name).join() === "minimize,maximize,close" && plain.every(([, x]) => x > 1040), plain);

await D.run(`const { style } = await __TAURI__.core.invoke("look"); fire("look", { style: { ...style, files: "columns" }, explorer: "columns", docked: false })`);
await sleep(100);
ok("the look of windows can be chosen apart from the bar", (await D.run(order)).every(([, x]) => x < 80));
// The large window stays open next to the desktop, so it has to hear about the bin, and it can be closed without our own button.
const binned = await D.run(`const full = () => document.querySelector("#stage .trash").classList.contains("full"), before = full(); fire("trash", { shown: true, full: true }); await new Promise((r) => setTimeout(r, 50)); return [before, full()]`);
ok("the preview follows the bin", binned.join() === "false,true", binned);
const kept = await D.run(`fire("center-section", 0); const rest = (ms) => new Promise((r) => setTimeout(r, ms)); await rest(200);
  const n = () => calls.filter(([m]) => m === "styles_change").length, r = [...document.querySelectorAll("input[type=range]")].find((x) => x.ariaLabel === "Zaokrąglenia");
  const set = (v) => { r.value = v; r.dispatchEvent(new Event("input", { bubbles: true })); };
  set(5); await rest(40); set(9); await rest(0); const before = n(); dispatchEvent(new KeyboardEvent("keydown", { key: "Alt" })); await rest(0); return [before, n()]`);
ok("a change still waiting is saved before Alt+F4", kept[1] === kept[0] + 1, kept);
const G = await open("dockyard", "dark", 2, { at: "music" }), marked = `return [...document.querySelectorAll(".called")].map((n) => document.getElementById(n.closest(".tab-page").getAttribute("aria-labelledby")).textContent).join("; ")`;
ok("the gear of a pop-up leads a new window to the music", (await G.run(marked)) === "Muzyka", await G.run(marked));
await G.run(`await new Promise((r) => setTimeout(r, 1900)); document.querySelectorAll(".section")[0].click(); await __TAURI__.core.invoke("leave_note", { note: { at: "limits" } }); fire("center-section", 2); await new Promise((r) => setTimeout(r, 350))`);
ok("and an open one to the limits", (await G.run(marked)) === "Limity; Limity", await G.run(marked));
const C = await centre();
await C.run(`document.querySelectorAll(".section")[2].click(); document.getElementById("enlarge").click()`);
ok("the pop-up opens the window on its section", (await said(C, "center_window"))[0]?.section === 2);
await C.run(`dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`);
ok("Escape still closes the pop-up", (await said(C, "close_popup")).length === 1);
ok("the pop-up has no title bar", await C.run(`return !document.getElementById("top").checkVisibility() && !document.documentElement.classList.contains("big")`));
end();
