// The bar: today's look against the last commit, the macOS style, and pieces in other places and widths. Nothing may overlap or stick out.
// `node tools/preview/panel.mjs looks` checks only the pictures and `clicks` only the running bar, so that both can go at once and each fits in the time.
// The comparison takes the old page from git: `node tools/preview/panel.mjs [looks] <commit>`, HEAD without it. After a deliberate change of the look it says BAD until the commit.
import http from "node:http"; import fs from "node:fs"; import path from "node:path"; import { execFileSync } from "node:child_process";
import { look, style, sleep, end } from "./preview.mjs"; import { agentOf, all, botOf, calendarOf, limitsOf, usageOf } from "./computer.mjs";
const ok = (name, good, extra = "") => console.log(good ? "ok  " : "BAD ", name, extra);
const logs = [], part = ["looks", "clicks"].find((name) => name === process.argv[2]);

/* ---- the fake program ---- */
const icon = (c) => "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="${c}"/><circle cx="16" cy="16" r="7" fill="#fff" fill-opacity=".8"/></svg>`);
const groups = (count, active = 1) => Array.from({ length: count }, (_, i) => ({ target: `app-${i}`, name: ["Notatki", "Visual Studio Code", "Poczta"][i % 3], windows: i % 3 === 2 ? [{ id: i, title: "Pierwsze" }, { id: i + 100, title: "Drugie" }] : [{ id: i, title: "Okno" }], active: i === active }));
const news = { on: true, ready: true, trouble: null, unread: 3, arrived: [], latest: { id: "a:1", kind: "merged", repo: "acme/dockyard", title: "Logowanie przez Google", number: 41, count: 1, into: null, who: "someone", when: new Date(Date.UTC(2026, 11, 25, 9)).toISOString(), url: "https://github.com/acme/dockyard" } };
const answers = (more = {}) => ({
  panel_ready: { groups: groups(more.apps ?? 6, more.active), shown: true, parts: { ...all, ...more.parts }, status: { volume: 60, muted: false, network: "wifi", battery: more.battery ?? null, charging: false } },
  weather: more.offline ? null : { place: { name: more.town ?? "Przykładowo" }, show_place: true, options: { unit: "celsius", beside: "text", details: true, hours: true, days: true, ...more.sky }, data: { current: { temperature_2m: more.cold ? -12 : 3.4, apparent_temperature: 1, weather_code: 2, is_day: 1 }, daily: { temperature_2m_min: [-3], temperature_2m_max: [5.4], precipitation_probability_max: [more.dry ?? 20] } } },
  music_state: { starting: false, track: { id: "t", title: "Nocny kurs przez całe miasto", artist: "Zespół", cover: "c", playing: true, position: 60_000, duration: 200_000, rate: 0, can: { play: true, pause: true, next: true, previous: true } } },
  music_cover: icon("#5fb3a3"), music_volume: { player: "a", level: 40, muted: false }, github_news: news, limits_state: more.limits ?? null, openbot_state: more.openbot ?? null, openbot_faces: more.openbot_faces ?? {}, notices_sign: more.notices ?? { fresh: 0, total: 0, number: false }, calendars_state: more.calendars ?? null, calendar_events: more.events ?? [], icon: icon("#4a8fe0"), agent_state: null,
  load_state: { cpu: 16, memory: { used: 18 * 2 ** 30, total: 32 * 2 ** 30 }, disks: [{ letter: "C", used: 5e11, total: 1e12 }], cpu_heat: more.heat ?? null, gpu: { name: "Karta", heat: 53 } },
  look: { style: more.style ?? style("dockyard"), docked: more.docked ?? false },
});
/** The same moment every time and no movement, so that two screenshots can be equal. */
const still = `{ const Real = Date, now = Real.UTC(2026, 11, 25, 12, 34, 20); window.Date = class extends Real { constructor(...a) { super(...(a.length ? a : [now])); } static now() { return now; } }; }`;
async function open(width, height, more = {}, scheme = "dark", from = null) {
  const page = await look("theme.css", answers(more), "panel-0", width, height, scheme);
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: still });
  await page.calm();
  // The glass lines up with the wallpaper by the screen, so the screen must be as wide as the bar.
  await page.send("Emulation.setDeviceMetricsOverride", { width, height, screenWidth: width, screenHeight: 1440, deviceScaleFactor: 1, mobile: false });
  await page.go(`${from ?? HERE}/panel.html`, 900);
  return page;
}
const HERE = `http://127.0.0.1:${process.env.PREVIEW_PORT ?? 9555}`;

/* ---- what must be true of every bar ---- */
/** Everything visible: islands, and in them the pieces. Neighbours must not touch, text must end with an ellipsis and not in half a letter. */
const measure = `const seen = (n) => n.offsetWidth > 0 && getComputedStyle(n).visibility !== "hidden"; const box = (n) => n.getBoundingClientRect();
  const pieces = [...document.querySelectorAll("[data-piece]")].filter((n) => seen(n)).map((n) => ({ name: n.dataset.piece, box: box(n) })).sort((a, b) => a.box.left - b.box.left);
  const isles = [...document.querySelectorAll(".area > *")].filter(seen).map((n) => ({ name: n.dataset.piece ?? [...n.children].filter(seen).map((c) => c.dataset.piece ?? "|").join("+"), box: box(n) })).sort((a, b) => a.box.left - b.box.left);
  const trouble = [];
  for (const list of [pieces, isles]) list.forEach((one, i) => { const next = list[i + 1]; if (next && one.box.right > next.box.left + 0.6) trouble.push(one.name + " overlaps " + next.name); });
  for (const { name, box: b } of [...pieces, ...isles]) if (b.left < -0.1 || b.right > innerWidth + 0.1 || b.top < -0.1 || b.bottom > innerHeight + 0.1) trouble.push(name + " sticks out");
  for (const { name, box: b } of pieces) if (Math.abs((b.top + b.bottom) / 2 - innerHeight / 2) > 0.6) trouble.push(name + " is not in the middle");
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walk.nextNode()) { const n = walk.currentNode.parentElement; if (!walk.currentNode.data.trim() || n.closest("#music-volume, #music-keys, #level, svg, script") || !seen(n)) continue;
    const range = document.createRange(); range.selectNodeContents(n); const t = range.getBoundingClientRect(); if (!t.width) continue;
    if (getComputedStyle(n).textOverflow === "ellipsis") { const w = box(n); if (n.scrollWidth > n.clientWidth && w.width < 16) trouble.push("a scrap of: " + n.textContent); if (w.bottom > innerHeight || w.top < 0) trouble.push("cut: " + n.textContent); continue; }
    for (let up = n; up !== document.body; up = up.parentElement) { const w = box(up); if (getComputedStyle(up).overflowX !== "visible" && (t.left < w.left - 0.6 || t.right > w.right + 0.6)) trouble.push("cut: " + n.textContent); }
    const home = n.closest("[data-piece]"); if (home && (t.left < box(home).left - 0.6 || t.right > box(home).right + 0.6)) trouble.push("out of its piece: " + n.textContent); }
  return { trouble, order: isles.map(({ name }) => name).join(" "), widths: Object.fromEntries(isles.map(({ name, box: b }) => [name, Math.round(b.width)])), wide: document.documentElement.scrollWidth };`;
async function check(name, page, expect = () => true) {
  const seen = await page.run(measure);
  ok(name, !seen.trouble.length && seen.wide <= (await page.run("return innerWidth")) && expect(seen), `${seen.order}  ${JSON.stringify(seen.widths)} ${seen.trouble.join("; ")}`);
  await page.shot(`p-${name.replaceAll(/[^a-z0-9]+/gi, "-")}`);
  logs.push(...page.log.splice(0));
  return seen;
}
/** A style as Rust hands it over: missing pieces stand where Dockyard has them. */
function made(id, change = {}) {
  const one = structuredClone(style(id)); Object.assign(one.bar, change.bar); Object.assign(one.widths, change.widths); if (change.corners !== undefined) one.corners = change.corners;
  const usual = style("dockyard").bar, placed = [...one.bar.left, ...one.bar.center, ...one.bar.right];
  for (const side of ["left", "center", "right"]) one.bar[side].push(...usual[side].filter((piece) => !["desktop", "notices"].includes(piece) && !placed.includes(piece)));
  if (!placed.includes("notices")) for (const side of ["left", "center", "right"]) if (one.bar[side].includes("clock")) one.bar[side].splice(one.bar[side].indexOf("clock"), 0, "notices");
  return one;
}

/* ---- today's look, before and after ---- */
const base = process.argv[part ? 3 : 2] ?? "HEAD", old = new Map();
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
const before = http.createServer((q, a) => {
  const file = q.url.slice(1);
  try { if (!old.has(file)) old.set(file, execFileSync("git", ["show", `${base}:ui/${file}`], { stdio: ["ignore", "pipe", "ignore"] })); } catch { return a.writeHead(404).end(); }
  a.writeHead(200, { "content-type": types[path.extname(file)] ?? "application/octet-stream" }).end(old.get(file));
});
await new Promise((r) => before.listen(0, "127.0.0.1", r));
const THERE = `http://127.0.0.1:${before.address().port}`;
const uri = (name) => `data:image/png;base64,${fs.readFileSync(`.preview/${name}.png`).toString("base64")}`;
// The old page may not know a piece that came later. The program of that time would not send it either.
const then = JSON.parse(execFileSync("git", ["show", `${base}:styles/dockyard.json`], { encoding: "utf8" }));
async function same(name, width, more, scheme) {
  const [was, is] = await Promise.all([open(width, 48, { ...more, style: then }, scheme, THERE), open(width, 48, more, scheme)]);
  const compare = async () => {
    await was.shot(`p-${name}-before`); await is.shot(`p-${name}-after`);
    return is.run(`const read = async (src) => { const i = new Image(); i.src = src; await i.decode(); const c = document.createElement("canvas"); c.width = i.width; c.height = i.height; const p = c.getContext("2d"); p.drawImage(i, 0, 0); return p.getImageData(0, 0, c.width, c.height); };
      const [a, b] = await Promise.all([read(${JSON.stringify(uri(`p-${name}-before`))}), read(${JSON.stringify(uri(`p-${name}-after`))})]); let count = 0, first = null, most = 0;
      for (let i = 0; i < a.data.length; i += 4) { const d = Math.max(...[0, 1, 2, 3].map((k) => Math.abs(a.data[i + k] - b.data[i + k]))); if (d) { count++; most = Math.max(most, d); first ??= [(i / 4) % a.width, Math.floor(i / 4 / a.width)]; } } return { count, first, most };`);
  };
  // A busy machine may still be drawing one of the two. A real difference stays.
  let seen = await compare();
  for (let more = 8; more && (seen.most > 1 || seen.count > 9); more--) { await sleep(700); seen = await compare(); }
  const { count, first, most } = seen;
  // The browser may round the edge of a blur differently by one level out of 255; nobody can see that.
  ok(`the same as ${base}: ${name}`, most < 2 && count < 10, count ? `${count} pixels, the first at ${first}, by up to ${most}` : "");
  logs.push(...was.log, ...is.log);
}
if (part !== "clicks") await Promise.all([["dark-2560", 2560, {}, "dark"], ["light-2560", 2560, {}, "light"], ["dark-1920", 1920, { apps: 9, battery: 55, heat: 48 }, "dark"], ["dark-1366", 1366, { apps: 8 }, "dark"]].map((one) => same(...one)));
before.close();

/* ---- macOS ---- */
const queue = []; // pages wait mostly for themselves, so a few go at once
async function through() {
  if (part === "clicks") queue.length = 0;
  await Promise.all(Array.from({ length: 5 }, async () => { while (queue.length) await queue.shift()(); }));
}
for (const [name, width, more, scheme] of [
  ["mac docked dark", 2560, { docked: true }, "dark"], ["mac docked light", 2560, { docked: true }, "light"], ["mac loose dark", 2560, {}, "dark"], ["mac loose light", 2560, {}, "light"],
  ["mac docked 1366", 1366, { docked: true, battery: 80 }, "dark"], ["mac loose 1366", 1366, { apps: 9 }, "light"],
]) queue.push(async () => {
  const page = await open(width, 32, { style: made("macos"), ...more }, scheme);
  await check(name, page, ({ order }) => order.includes("apps") === !more.docked && order.startsWith("start title weather")); await page.close();
});

/* ---- other orders, widths and heights ---- */
const shuffled = { left: ["clock", "github", "start", "apps"], center: ["music", "status", "weather"], right: ["search", "meters", "desktop", "assistant", "title", "tray"] };
const apart = { left: ["search", "weather", "start", "clock"], center: ["apps", "assistant"], right: ["music", "tray", "github", "meters", "status", "desktop"] };
const crowd = { left: ["start", "search", "assistant", "apps", "title", "weather", "music", "github", "meters", "tray", "status", "clock", "desktop"], center: [], right: [] };
const wide = { weather: 360, music: 480, github: 480 }, narrow = { weather: 64, music: 42, github: 42 };
if (part !== "clicks") { const page = await open(1920, 48, { style: made("dockyard", { bar: apart }) }), seen = await page.run(`fire("status", { volume: 60, muted: false, network: "wifi", battery: 15, charging: false }); ${measure}`);
  ok("a battery that comes later gets its room at once", !seen.trouble.length, seen.trouble.join("; ")); logs.push(...page.log); await page.close(); }
for (const [name, width, height, id, change, more, scheme, expect] of [
  ["shuffled islands", 2560, 48, "dockyard", { bar: shuffled }, {}, "dark"],
  ["shuffled islands 1366", 1366, 48, "dockyard", { bar: shuffled }, {}, "light"],
  ["shuffled strip 1366", 1366, 32, "macos", { bar: shuffled }, {}, "dark"],
  ["separated islands", 1920, 48, "dockyard", { bar: apart }, { battery: 15 }, "dark"],
  ["wide islands", 2560, 48, "dockyard", { widths: wide }, {}, "dark", ({ widths }) => widths.weather === 360 && widths.music === 480 && widths.github === 214],
  ["wide in the right area", 2560, 48, "dockyard", { bar: { left: ["start", "search", "apps", "assistant"], center: [], right: ["weather", "music", "github", "meters", "status", "clock"] }, widths: wide }, {}, "dark", ({ widths }) => widths.weather === 360 && widths.music === 480 && widths.github === 480],
  ["narrow islands", 2560, 48, "dockyard", { widths: narrow }, { cold: true }, "light", ({ widths }) => widths.weather === 64 && widths.music === 42 && widths.github === 42],
  ["narrow strip", 1366, 32, "macos", { widths: narrow }, { cold: true, docked: true }, "dark"],
  ["low islands on top", 1920, 32, "dockyard", { bar: { edge: "top", height: 32 } }, { battery: 60 }, "dark"],
  ["lowest strip", 1920, 28, "macos", { bar: { height: 28 } }, { docked: true }, "dark"],
  ["lowest islands", 1920, 28, "dockyard", { bar: { edge: "top", height: 28 } }, {}, "light"],
  ["high strip", 1920, 48, "macos", { bar: { height: 48 } }, { docked: true }, "light"],
  ["medium strip", 1920, 42, "macos", { bar: { height: 42 } }, {}, "dark"],
  ["strip at the bottom", 1920, 48, "macos", { bar: { edge: "bottom", height: 32 } }, {}, "dark"],
  ["everything on the left 1366", 1366, 48, "dockyard", { bar: crowd }, { apps: 12 }, "dark"],
  ["everything on the left in a strip 1366", 1366, 32, "macos", { bar: crowd }, { apps: 12 }, "light"],
  ["too many programs 1366", 1366, 48, "dockyard", {}, { apps: 40 }, "dark"],
  ["new notifications", 2560, 48, "dockyard", {}, { notices: { fresh: 3, total: 7, number: false } }, "dark", ({ order }) => order.endsWith("tray+status+notices+clock+desktop")],
  ["new notifications on a strip", 1920, 32, "macos", {}, { docked: true, notices: { fresh: 3, total: 7, number: false } }, "light", ({ order }) => order.endsWith("status+notices+clock")],
  ["counted notifications", 2560, 48, "dockyard", {}, { notices: { fresh: 12, total: 40, number: true } }, "light"],
  ["counted notifications on the lowest strip", 1920, 28, "macos", { bar: { height: 28 } }, { docked: true, notices: { fresh: 340, total: 400, number: true } }, "dark"],
  ["no bell", 2560, 48, "dockyard", {}, { parts: { notices: false } }, "dark", ({ order }) => order.endsWith("tray+status+clock+desktop")],
  ["almost nothing on", 1366, 32, "macos", {}, { docked: true, active: -1, parts: { weather: false, music: false, meters: false, assistant: false } }, "dark", ({ order }) => order === "start github tray+search status+notices+clock" || order === "start github tray search status+notices+clock"],
]) {
  if (process.env.ONLY && !name.includes(process.env.ONLY)) continue;
  queue.push(async () => { const page = await open(width, height, { style: made(id, change), ...more }, scheme); await check(name, page, expect); await page.close(); });
}
await through();

/* ---- what stands next to the degrees ---- */
const sight = `const n = document.querySelector("#weather"), text = n.querySelector("#weather-text"), seen = text.offsetWidth > 0, b = n.querySelector("b").getBoundingClientRect(), home = n.getBoundingClientRect();
  return { now: n.querySelector("b").textContent, text: seen ? text.textContent : null, cut: seen && text.scrollWidth > text.clientWidth + 1, small: n.classList.contains("small"), width: Math.round(home.width), after: Math.round(home.right - b.right), inside: b.right <= home.right - 2, title: n.title, kept: JSON.parse(localStorage.getItem("bar panel-0") ?? "{}").weather?.[0] ?? null }`;
const full = "Przykładowo: 3°, Częściowe zachmurzenie\nOdczuwalna 1°\nDziś od −3° do 5°, Opady 20%";
for (const [name, width, height, id, change, more, scheme, expect] of [
  ["weather beside nothing", 2560, 48, "dockyard", {}, { sky: { beside: "nothing" } }, "dark", (s) => s.text === null && s.width < 90 && !s.small],
  ["weather beside nothing in a wide field", 2560, 48, "dockyard", { widths: { weather: 300 } }, { sky: { beside: "nothing" } }, "light", (s) => s.text === null && s.width < 90 && !s.small],
  ["weather beside nothing in a narrow field", 2560, 48, "dockyard", { widths: { weather: 64 } }, { sky: { beside: "nothing" }, cold: true }, "dark", (s) => s.text === null && s.small && s.width === 64],
  ["weather beside nothing on a strip", 1920, 32, "macos", {}, { sky: { beside: "nothing" }, docked: true }, "dark", (s) => s.text === null && s.width < 86],
  ["weather beside text", 2560, 48, "dockyard", {}, {}, "dark", (s) => s.text === "Częściowe zachmurzenie"],
  ["weather beside feels", 2560, 48, "dockyard", {}, { sky: { beside: "feels" } }, "light", (s) => s.text === "Odczuwalna 1°"],
  ["weather beside place", 2560, 48, "dockyard", {}, { sky: { beside: "place" } }, "dark", (s) => s.text === "Przykładowo"],
  ["weather beside a long place", 2560, 48, "dockyard", {}, { sky: { beside: "place" }, town: "Llanfairpwllgwyngyllgogerychwyrndrobwllllantysiliogogogoch" }, "dark", (s) => s.width === 300 && s.cut],
  ["weather beside range", 2560, 48, "dockyard", {}, { sky: { beside: "range" } }, "dark", (s) => s.text === "od −3° do 5°"],
  ["weather beside rain", 2560, 48, "dockyard", {}, { sky: { beside: "rain" } }, "light", (s) => s.text === "Opady 20%"],
  ["weather beside range on a strip", 1920, 32, "macos", {}, { sky: { beside: "range", unit: "fahrenheit" }, docked: true }, "light", (s) => s.now === "38°" && s.text === "od 27° do 42°"],
  ["weather beside range in a narrow field", 2560, 48, "dockyard", { widths: { weather: 64 } }, { sky: { beside: "range" } }, "dark", (s) => s.text === null && s.small && s.width === 64],
  ["weather beside feels on a full bar", 1366, 48, "dockyard", { bar: crowd }, { sky: { beside: "feels" }, apps: 9 }, "dark", (s) => s.text === "Odczuwalna 1°" || (s.text === null && s.small)],
]) queue.push(async () => {
  const page = await open(width, height, { style: made(id, change), ...more }, scheme);
  await check(name, page); const s = await page.run(sight);
  ok(`${name}: the content`, expect(s) && s.inside && (s.cut ? s.width === 300 : true) && s.title.split("\n").length === 3 && (s.title === full || more.cold || more.town || more.sky?.unit), JSON.stringify(s));
  await page.close();
});
await through();
if (part !== "clicks") { // Changes one after another while running: the width follows, is remembered, and a late answer from before the change is ignored.
  const page = await open(2560, 48, {});
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `{ window.next = {}; window.late = 0; const ask = __TAURI__.core.invoke; __TAURI__.core.invoke = async (name, args) => { if (name !== "weather") return ask(name, args); const mine = { ...next }, wait = late, answer = await ask(name, args); await new Promise((r) => setTimeout(r, wait)); return { ...answer, options: { ...answer.options, ...mine } }; }; }` });
  await page.go("", 900);
  const put = (change, wait = 80) => page.run(`next = ${JSON.stringify(change)}; fire("place"); await new Promise((r) => setTimeout(r, ${wait}))`), first = await page.run(sight);
  await put({ beside: "nothing" }); const none = await page.run(sight); await put({ beside: "feels" }); const feels = await page.run(sight); await put({ beside: "text" }); const back = await page.run(sight);
  ok("weather changes while running", none.width < feels.width && feels.width < back.width && back.width === first.width && [none, feels, back].every((s) => Math.abs(s.kept - s.width) <= 1), JSON.stringify([first, none, feels, back].map((s) => [s.text, s.width, s.kept])));
  await page.run(`late = 250`); await put({ beside: "nothing" }, 0); await page.run(`late = 0`); await put({ beside: "rain" }, 400);
  ok("a late forecast does not bring the old choice back", (await page.run(sight)).text === "Opady 20%", JSON.stringify(await page.run(sight)));
  logs.push(...page.log); await page.close();
}

/* ---- limits ---- */
const NOW = Date.UTC(2026, 11, 25, 12, 34, 20) / 1000, soon = NOW + 7500, later = NOW + 4 * 86400;
const usage = (session, week) => usageOf({ used: session, resets: soon }, { used: week, resets: later });
const limits = (session, week, more = {}, options = {}) => limitsOf([{ id: "claude", who: "ania@example.com", usage: usage(session, week), seen: NOW - 100, ...more }, { id: "codex", trouble: "signedOut" }, { id: "gemini", trouble: "missing" }], options);
const three = (options = {}, more = {}) => limitsOf([{ id: "claude", who: "ania@example.com", usage: usage(41, 9) }, { id: "claude-1", who: "praca@example.com", usage: usage(12, 80), on: true, chosen: true, ...more }, { id: "codex", who: "ania@example.com", usage: usage(2, 96) }, { id: "gemini", trouble: "missing" }], options);
const two = (a, b, c, d) => limitsOf([{ id: "claude", who: "ania@example.com", usage: usage(a, b) }, { id: "codex", who: "ania@example.com", usage: usage(c, d) }]);
const clockOf = (at) => new Date(at * 1000).toLocaleTimeString("pl", { hour: "numeric", minute: "2-digit" });
// One account: the tones of both rings, then the lines next to them.
const gauges = `const box = document.querySelector("#limits"), seen = (n) => n.getBoundingClientRect().width > 0;
  return { list: [...box.querySelectorAll(".account")].filter(seen).map((n) => [n.querySelector(".rings-two").dataset.kind + (seen(n.querySelector(".who")) ? ":" + n.querySelector(".who").innerText : ""), ...["session", "week"].map((k) => { const a = n.querySelector(".arc." + k); return getComputedStyle(a).opacity === "0" ? "-" : Math.round(parseFloat(a.style.getPropertyValue("--part"))) + (a.classList.contains("hot") ? "hot" : a.classList.contains("warm") ? "warm" : ""); }), ...[...n.querySelectorAll(".line")].map((l) => [...l.children].filter(seen).map((c) => c.innerText).join(" ")).filter(Boolean)].join("|")),
    out: [...box.querySelectorAll(".account *")].filter((n) => seen(n) && (n.getBoundingClientRect().right > box.getBoundingClientRect().right + 1 || n.getBoundingClientRect().bottom > box.getBoundingClientRect().bottom + 1)).length, logo: Math.round(box.querySelector(".logo")?.getBoundingClientRect().width ?? 0), stale: Boolean(box.querySelector(".stale")), tone: box.querySelector(".arc.session") && getComputedStyle(box.querySelector(".arc.session")).stroke, width: box.offsetWidth,
    // Each field with its own hint, and how far the wallpaper behind it is from where the desktop has it.
    ...(() => { const isles = [...box.querySelectorAll(".limits-isle")].filter(seen); return { title: isles.map((n) => n.title).join("\\n\\n"), hints: isles.map((n) => n.title.split("\\n")[0]),
      drift: Math.max(...isles.map((n) => { const [, share, move] = /^(?:calc\\()?(?:([\\d.]+)%)?(?: \\+ )?(-?[\\d.]+px)?/.exec(getComputedStyle(n).getPropertyValue("--at-x").trim()), b = n.getBoundingClientRect(); return Math.abs((parseFloat(share ?? 0) / 100) * (b.width - innerWidth) + parseFloat(move ?? 0) + b.left); })) }; })() }`;
const on = { parts: { limits: true } }, tight = { left: ["weather", "music", "github", "limits"], center: ["start", "search", "assistant", "apps", "meters"], right: ["tray", "status", "clock"] };
const has = (s, ...list) => s.list.join(" / ") === list.join(" / ") && !s.out;
for (const [name, width, height, id, change, more, scheme, expect] of [
  ["limits on islands", 2560, 48, "dockyard", {}, { limits: limits(41, 9) }, "dark", (s) => has(s, "claude|59|91|5 godz. 59%|Tydz. 91%") && s.logo >= 13 && s.title.includes(`Odnowi się o ${clockOf(soon)}, za 2 godz. 5 min`) && s.title.includes("ania@example.com")],
  ["limits on islands light", 2560, 48, "dockyard", {}, { limits: limits(82, 100) }, "light", (s) => /^claude\|18warm\|-\|5 godz\. 18%\|\S+ \d+:\d\d 0%$/.test(s.list.join())],
  ["limits of three accounts", 3440, 48, "dockyard", {}, { limits: three() }, "dark", (s) => s.list.length === 3 && s.list[1] === "claude|88|20warm|5 godz. 88%|Tydz. 20%" && s.list[2].startsWith("codex|98|4hot|") && s.hints.join("; ") === "Claude, ania@example.com; Claude, praca@example.com; Codex, ania@example.com" && s.drift < 1 && !s.out],
  ["limits with everything", 3840, 48, "dockyard", {}, { limits: three({ reset: true, name: true, brand: true }) }, "dark", (s) => s.list.length === 3 && s.tone === "rgb(217, 119, 87)" && !s.out],
  ["limits with everything light", 3840, 48, "dockyard", {}, { limits: three({ reset: true, name: true, brand: true }) }, "light", (s) => s.list.length === 3 && !s.out],
  ["limits of one with everything", 2560, 48, "dockyard", {}, { limits: limits(41, 9, {}, { reset: true, name: true, brand: true }) }, "dark", (s) => s.list[0].startsWith(`claude:ania|59|91|5 godz. 59% o ${clockOf(soon)}|`) && !s.out],
  ["limits together", 3440, 48, "dockyard", {}, { limits: three({ apart: false }) }, "dark", (s) => s.list.length === 3 && s.hints.join() === "Limity" && s.title.includes("praca@example.com") && s.title.includes("Codex") && s.drift < 1 && !s.out],
  ["limits together on a strip", 2560, 32, "macos", {}, { docked: true, limits: three({ apart: false }) }, "light", (s) => s.list.length === 3 && s.hints.join() === "Limity" && !s.out],
  ["limits together made narrow", 2560, 48, "dockyard", { widths: { limits: 42 } }, { limits: three({ apart: false }) }, "dark", (s) => has(s, "claude|59|91", "claude|88|20warm", "codex|98|4hot") && s.hints.length === 1],
  ["limits apart on the right", 3440, 48, "dockyard", { bar: { left: ["weather"], center: ["start", "search", "apps"], right: ["limits", "tray", "status", "clock"] } }, { limits: three({ detail: "rings" }) }, "dark", (s) => s.hints.length === 3 && s.drift < 1.5 && !s.out],
  ["limits apart in the centre", 3440, 48, "dockyard", { bar: { left: ["weather"], center: ["start", "search", "apps", "limits"], right: ["tray", "status", "clock"] } }, { limits: three() }, "light", (s) => s.hints.length === 3 && s.drift < 1.5 && !s.out],
  ["limits as rings only", 2560, 48, "dockyard", {}, { limits: three({ detail: "rings" }) }, "light", (s) => has(s, "claude|59|91", "claude|88|20warm", "codex|98|4hot")],
  ["limits on a strip", 2560, 32, "macos", {}, { docked: true, limits: limits(93, 80) }, "dark", (s) => has(s, `claude|7hot|20warm|o ${clockOf(soon)} 7%|Tydz. 20%`)],
  ["limits of three on a strip", 2560, 32, "macos", {}, { docked: true, limits: three({ brand: true }) }, "light", (s) => s.list.length === 3 && !s.out],
  ["limits made narrow keep a picture of every account", 2560, 48, "dockyard", { widths: { limits: 42 } }, { limits: three() }, "dark", (s) => has(s, "claude|59|91", "claude|88|20warm", "codex|98|4hot") && s.hints.length === 3 && s.drift < 1.5],
  ...["session", "week"].map((windows) => [`limits with the ${windows} only`, 2560, 48, "macos", { bar: { height: 48 } }, { docked: true, limits: three({ windows, detail: "numbers" }) }, windows === "week" ? "light" : "dark", (s) => s.list.length === 3 && s.list[0] === (windows === "week" ? "claude|59|91|91" : "claude|59|91|59") && !s.out]),
  ["limits with the session only, and a plan that has no session", 2560, 48, "macos", { bar: { height: 48 } }, { docked: true, limits: limitsOf([{ id: "claude", who: "ania@example.com", usage: usage(41, 9) }, { id: "codex", who: "ania@example.com", usage: { ...usage(2, 40), session: null } }], { windows: "session", detail: "numbers" }) }, "dark", (s) => s.list[0] === "claude|59|91|59" && s.list[1] === "codex|-|60|60" && !s.out],
  ...["small", "large"].flatMap((size) => ["rings", "full"].map((detail) => [`limits ${size} ${detail}`, 2560, 48, "macos", { bar: { height: 48 } }, { docked: true, limits: three({ size, detail }) }, "dark", (s) => s.list.length === 3 && !s.out && (size === "large" ? s.logo >= 15 : s.logo <= 14)])),
  ...[28, 32].map((height) => [`large limits on a strip of ${height}`, 2560, height, "macos", { bar: { height } }, { docked: true, limits: three({ size: "large" }) }, "dark", (s) => s.list.length === 3 && !s.out]),
  ["limits with numbers", 3440, 48, "dockyard", {}, { limits: three({ detail: "numbers", name: true }) }, "dark", (s) => s.list.length === 3 && s.list[0].endsWith("|59|91|59|91") && s.list[0].startsWith("claude:") && !s.out],
  ["limits as one ring on a strip", 1920, 32, "macos", { widths: { limits: 42 } }, { docked: true, limits: limits(70, 64) }, "light", (s) => has(s, "claude|30|36")],
  ["narrow limits", 2560, 48, "dockyard", { widths: { limits: 130 } }, { limits: three({ apart: false }) }, "light", (s) => s.list.length === 3 && s.list[0] === "claude|59|91|59|91" && s.width < 230],
  ["narrow limits apart", 2560, 48, "dockyard", { widths: { limits: 130 } }, { limits: three() }, "light", (s) => s.list.length === 3 && s.list[0] === "claude|59|91|59|91" && s.width < 260],
  // Numbers stay next to the rings where only they fit, and spare width never pushes the rings apart.
  ...["dark", "light"].map((scheme) => [`two limits in little width ${scheme}`, 2560, 48, "macos", { widths: { limits: 130 }, bar: { height: 48 } }, { docked: true, limits: two(4, 13, 27, 61) }, scheme, (s) => has(s, "claude|96|87|96|87", "codex|73|39|73|39") && s.width <= 130]),
  ["two limits in little width, one used up", 2560, 48, "macos", { widths: { limits: 130 }, bar: { height: 48 } }, { docked: true, limits: two(100, 44, 27, 61) }, "dark", (s) => has(s, "claude|-|56|0|56", "codex|73|39|73|39") && s.width <= 130],
  // A chosen account without its program has a ring, but no room is kept for its numbers.
  ["two limits and a program that is not there", 2560, 48, "macos", { widths: { limits: 130 }, bar: { height: 48 } }, { docked: true, limits: limitsOf([...two(4, 13, 27, 61).sources, { id: "gemini", chosen: true, trouble: "missing" }]) }, "dark", (s) => has(s, "claude|96|87|96|87", "codex|73|39|73|39", "gemini|-|-") && s.width < 180],
  ["two limits in little width on a low strip", 2560, 32, "macos", { widths: { limits: 150 } }, { docked: true, limits: two(4, 13, 27, 61) }, "dark", (s) => s.list.length === 2 && s.width <= 152],
  ["wide limits", 2560, 32, "macos", { widths: { limits: 360 } }, { docked: true, limits: limits(12, 64) }, "dark", (s) => s.width < 360 && has(s, "claude|88|36|5 godz. 88%|Tydz. 36%")],
  ["limits with little room", 1366, 48, "dockyard", { bar: tight }, { apps: 9, limits: three() }, "dark", (s) => s.list.length >= 1 && !s.out],
  ["limits on the lowest strip", 1920, 28, "macos", { bar: { height: 28 } }, { docked: true, limits: limits(100, 7) }, "dark", (s) => s.list[0].startsWith("claude|-|93|") && !s.out],
  ["limits not known", 2560, 48, "dockyard", {}, { limits: limits(0, 0, { usage: null, seen: null, trouble: "signedOut" }) }, "dark", (s) => has(s, "claude|-|-|5 godz. –|Tydz. –") && s.title.includes("czeka na logowanie")],
  ["limits from before", 2560, 48, "dockyard", {}, { limits: limits(41, 9, { trouble: "offline" }) }, "light", (s) => s.stale && s.list[0].startsWith("claude|59") && s.title.includes("Brak połączenia")],
  ["limits after a reset", 2560, 48, "dockyard", {}, { limits: limits(41, 9, { usage: usageOf({ used: 97, resets: NOW - 60 }, { used: 9, resets: later }) }) }, "dark", (s) => has(s, "claude|-|91|5 godz. –|Tydz. 91%") && s.title.includes("odnowił się")],
  ["limits of nobody", 2560, 48, "dockyard", {}, { limits: limitsOf([{ id: "claude", on: false, chosen: true }]) }, "dark", (s) => !s.list.length && s.width > 20 && s.title.includes("Wybierz konta")],
]) {
  if (process.env.ONLY && !name.includes(process.env.ONLY)) continue;
  queue.push(async () => {
    const page = await open(width, height, { ...on, style: made(id, change), ...more }, scheme), seen = await page.run(gauges);
    await check(name, page, ({ order }) => order.includes("limits") && expect(seen));
    if (!expect(seen)) console.log("     ", JSON.stringify(seen));
    await page.close();
  });
}

/* ---- OpenBot ---- */
const agents = (...times) => botOf({ scripts: true, agents: times.map((time, i) => agentOf(["Ada", "Bruno", "Celina", "Darek", "Ewa"][i], ["Raport dzienny", time])) });
const doing = (...states) => { const all = agents(...states.map(() => soon)); return { ...all, agents: all.agents.map((agent, i) => ({ ...agent, status: states[i], since: states[i] === "working" ? NOW - 330 : null })) }; };
const many = (count) => { const [one] = agents(false).agents; return botOf({ scripts: true, agents: Array.from({ length: count }, (_, i) => ({ ...one, id: `agent-${i}`, name: `Agent ${i + 1}` })) }); };
const robot = `const box = document.querySelector("#openbot"), seen = (n) => n.getBoundingClientRect().width > 0, dot = getComputedStyle(box.querySelector(".bot"), "::after"), text = box.querySelector("small"), faces = [...box.querySelectorAll(".bot-face")].filter(seen), face = (faces[0] ?? box.querySelector(".bot svg")).getBoundingClientRect(), home = box.getBoundingClientRect();
  return { text: [...box.querySelectorAll(".names > *")].filter(seen).map((n) => n.innerText).join(" | "), cut: seen(text) && text.scrollWidth > text.clientWidth, dot: seen(box.querySelector(".bot")) && dot.content !== "none" && dot.backgroundColor, faces: faces.length, more: [...box.querySelectorAll(".faces i")].filter(seen)[0]?.innerText ?? null, tips: faces.map((n) => n.title), pictures: faces.filter((n) => n.querySelector("img")?.naturalWidth).length, away: box.classList.contains("away"), marks: faces.map((n) => n.className.replace("bot-face", "").replace("picture", "").trim()), inside: [...box.querySelectorAll(".faces > *, .names")].filter(seen).every((n) => { const r = n.getBoundingClientRect(); return r.left >= home.left && r.right <= home.right + 1 && r.top >= home.top && r.bottom <= home.bottom; }), dim: getComputedStyle(box.querySelector(".bot svg")).opacity < 1, off: Math.abs((face.left + face.right - home.left - home.right) / 2), title: box.title, width: box.offsetWidth }`;
const bot = { parts: { openbot: true } }, crew = agents(soon, later, false), beside = { left: ["weather", "music", "github", "openbot"], center: ["start", "search", "assistant", "apps", "meters"], right: ["tray", "status", "clock"] };
const told = (s, text) => s.text === `OpenBot | ${text}` && !s.cut;
for (const [name, width, height, id, change, more, scheme, expect] of [
  ["openbot with agents", 2560, 48, "dockyard", {}, { openbot: crew }, "dark", (s) => !s.text && s.title.startsWith("OpenBot 0.95.0\nDziała\nAda: Raport dzienny, o ") && s.faces === 3 && !s.more && !s.dot && s.inside && s.width < 130],
  ["openbot with agents light", 2560, 48, "dockyard", {}, { openbot: crew }, "light", (s) => !s.text && s.faces === 3 && !s.dot && s.inside],
  ["openbot running", 2560, 48, "dockyard", {}, { openbot: botOf() }, "light", (s) => told(s, "Działa") && s.dot && !s.dim],
  ["openbot on a server", 2560, 48, "dockyard", {}, { openbot: { ...doing("ready", "working"), installed: false, running: false, server: true } }, "dark", (s) => !s.text && s.faces === 2 && s.marks.join() === "ready,working" && s.tips.join("; ") === "Ada; Bruno, pracuje od 5 min" && s.inside],
  ["openbot on a silent server", 2560, 48, "dockyard", {}, { openbot: { ...doing(null, null), installed: false, running: false, server: true, trouble: "away" } }, "light", (s) => !s.text && s.faces === 2 && s.away && s.title.includes("Serwer nie odpowiada") && s.inside],
  ["openbot on a server without access", 2560, 48, "dockyard", {}, { openbot: botOf({ installed: false, running: false, server: true, trouble: "refused" }) }, "dark", (s) => told(s, "Brak dostępu") && s.dim && s.inside],
  ["openbot closed", 2560, 48, "dockyard", {}, { openbot: botOf({ running: false }) }, "dark", (s) => told(s, "Wyłączony") && !s.dot && s.dim],
  ["openbot missing", 2560, 48, "dockyard", {}, { openbot: botOf({ installed: false, version: null, running: false }) }, "light", (s) => told(s, "Nie zainstalowany") && !s.dot && s.dim],
  ["openbot one agent", 2560, 48, "dockyard", {}, { openbot: agents(false) }, "dark", (s) => !s.text && s.faces === 1 && !s.more && s.inside],
  ["openbot five agents", 2560, 48, "dockyard", {}, { openbot: agents(NOW - 60, later, later, false, null) }, "dark", (s) => !s.text && s.faces === 5 && !s.more && s.inside],
  ["openbot forty agents", 3440, 48, "dockyard", {}, { openbot: many(40) }, "dark", (s) => s.faces > 12 && (s.faces === 40 ? !s.more : s.more === `+${40 - s.faces}`) && s.inside],
  ["openbot forty agents in 200", 2560, 48, "dockyard", { widths: { openbot: 200 } }, { openbot: many(40) }, "light", (s) => s.faces > 3 && s.width <= 200 && s.width > 160 && s.more === `+${40 - s.faces}` && s.inside],
  // Its own setting, because the bar remembers the width of a widget and the pages checked at the same time share that memory.
  ["openbot not known yet", 2560, 48, "dockyard", { widths: { openbot: 301 } }, {}, "dark", (s) => s.text === "OpenBot" && !s.dot],
  ["openbot narrow", 2560, 48, "dockyard", { widths: { openbot: 42 } }, { openbot: crew }, "dark", (s) => s.width === 42 && !s.text && s.off < 0.6 && s.faces === 1 && !s.more && s.inside],
  ["openbot narrow light", 2560, 48, "dockyard", { widths: { openbot: 42 } }, { openbot: botOf({ running: false }) }, "light", (s) => s.width === 42 && !s.text && s.off < 0.6],
  ["openbot at 94", 2560, 48, "dockyard", { widths: { openbot: 94 } }, { openbot: agents(false, false, false, false, false) }, "light", (s) => s.width <= 94 && s.faces === 2 && s.more === "+3" && s.inside],
  ["openbot wide", 3440, 48, "dockyard", { widths: { openbot: 900 } }, { openbot: crew }, "dark", (s) => s.width < 130 && s.faces === 3 && !s.more && s.inside],
  ["openbot on a strip", 2560, 32, "macos", {}, { docked: true, openbot: crew }, "dark", (s) => !s.text && s.faces === 3 && !s.more && s.inside],
  ["openbot on a strip light", 2560, 32, "macos", {}, { docked: true, openbot: botOf({ running: false }) }, "light", (s) => told(s, "Wyłączony") && s.dim],
  ["openbot narrow on a strip", 1920, 32, "macos", { widths: { openbot: 42 } }, { docked: true, openbot: crew }, "light", (s) => !s.text && s.width < 42 && s.off < 0.6 && s.faces === 1 && !s.more && s.inside],
  ["openbot on the lowest strip", 1920, 28, "macos", { bar: { height: 28 } }, { docked: true, openbot: crew }, "dark", (s) => !s.text && s.faces === 3 && s.inside],
  ["openbot with little room", 1366, 48, "dockyard", { bar: beside }, { apps: 9, openbot: many(12) }, "dark", (s) => s.width >= 42 && s.faces >= 1 && s.faces < 12 && s.inside],
  ["openbot next to limits", 3440, 48, "dockyard", {}, { parts: { limits: true, openbot: true }, limits: limits(41, 9), openbot: crew }, "dark", (s) => s.faces === 3 && s.inside],
  ["openbot needs a person", 2560, 48, "dockyard", {}, { openbot: doing("working", "ready", "needsPerson") }, "dark", (s) => s.marks.join() === "working,ready,needsPerson" && s.tips[2] === "Celina, czeka na Ciebie" && s.inside],
  ["openbot with a queue", 2560, 48, "dockyard", {}, { openbot: doing("ready", "queued") }, "light", (s) => s.marks[1] === "queued" && s.inside],
  ["openbot with pictures", 2560, 48, "dockyard", {}, { openbot: doing("ready", "working"), openbot_faces: { "id-Ada": icon("#d07a4f") } }, "dark", (s) => s.faces === 2 && s.pictures === 1 && s.inside],
  ["openbot with pictures on a strip", 2560, 32, "macos", {}, { docked: true, openbot: doing("needsPerson", "working", "ready", "ready", "ready"), openbot_faces: { "id-Ada": icon("#d07a4f"), "id-Ewa": icon("#4a8fe0") } }, "light", (s) => s.faces === 5 && s.pictures === 2 && s.inside],
  ["openbot narrow at work", 1920, 32, "macos", { widths: { openbot: 42 } }, { docked: true, openbot: doing("ready", "needsPerson") }, "dark", (s) => s.faces === 1 && s.marks[0] === "needsPerson" && s.off < 0.6 && s.inside],
]) {
  if (process.env.ONLY && !name.includes(process.env.ONLY)) continue;
  queue.push(async () => {
    const page = await open(width, height, { ...bot, style: made(id, change), ...more }, scheme), seen = await page.run(robot);
    await check(name, page, ({ order }) => order.includes("openbot") && expect(seen));
    if (!expect(seen)) console.log("     ", JSON.stringify(seen));
    await page.close();
  });
}
await through();

/* ---- the hint of the clock says what comes next today ---- */
if (!process.env.ONLY && part !== "looks") {
  const now = Date.UTC(2026, 11, 25, 12, 34, 20), from = (title, start, more = {}) => ({ calendar: 1, title, place: null, meeting: null, start: new Date(now + start * 60000).toISOString(), end: new Date(now + (start + 30) * 60000).toISOString(), whole: false, ...more });
  const events = [from("Trwa", -10), from("Później", 90), from("Rozmowa", 45), from("Jutro", 24 * 60), { ...from("Święto", 0), start: "2026-12-25T00:00:00", end: "2026-12-26T00:00:00", whole: true }], some = (on) => ({ calendars: [calendarOf(1, "Praca", "teal", { on })], most: 8 });
  const page = await open(1920, 48, { calendars: some(true), events }), lines = () => page.run(`await new Promise((r) => setTimeout(r, 1200)); return document.querySelector("#clock").title.split("\\n")`), hour = new Date(now + 45 * 60000).toLocaleTimeString("pl", { hour: "2-digit", minute: "2-digit" });
  let seen = await lines(); ok("the clock says what comes next today", seen.length === 2 && seen[0].includes("25 grudnia 2026") && seen[1] === `Następne: ${hour} Rozmowa`, JSON.stringify(seen));
  await page.run(`fire("calendars", ${JSON.stringify(some(false))})`); seen = await lines(); ok("and only the day, when no calendar is on", seen.length === 1, JSON.stringify(seen)); await page.close();
}

/* ---- changing the style in a running bar ---- */
if (!process.env.ONLY && part !== "looks") {
  const page = await open(1920, 48, { apps: 6 });
  const put = (id, change, docked, wait = 150) => page.run(`fire("look", ${JSON.stringify({ style: made(id, change), docked })}); await new Promise((r) => setTimeout(r, ${wait}))`);
  const mouse = async (type, selector, more = {}) => { const [x, y] = await page.run(`const b = document.querySelector('${selector}').getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]`); await page.send("Input.dispatchMouseEvent", { type, x, y, ...more }); };
  const click = async (selector) => { await mouse("mousePressed", selector, { button: "left", clickCount: 1 }); await mouse("mouseReleased", selector, { button: "left", clickCount: 1 }); await sleep(60); };
  const last = (name) => page.run(`return calls.filter(([n]) => n === "${name}").at(-1)?.[1] ?? null`);
  await page.run(`window.kept = [...document.querySelectorAll("[data-piece], #apps .tile, #weather-icon > *, #music-cover img")]; window.moves = document.querySelector("#weather-icon").getAnimations({ subtree: true });`);
  await put("dockyard", { bar: shuffled }, false); await put("dockyard", { bar: crowd }, false); await put("dockyard", {}, false);
  ok("moving keeps the same elements", await page.run(`const now = [...document.querySelectorAll("[data-piece], #apps .tile, #weather-icon > *, #music-cover img")]; return now.length === kept.length && now.every((n) => kept.includes(n))`));
  ok("moving does not restart the weather icon", await page.run(`const now = document.querySelector("#weather-icon").getAnimations({ subtree: true }); return now.length === moves.length && now.every((m) => moves.includes(m))`));
  // A piece put away for a moment gets fresh animations. Left alone they redraw the bar with every refresh of the screen, all day long.
  await page.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "no-preference" }] });
  await page.run(`const piece = document.querySelector("#weather"); piece.style.display = "none"; piece.offsetWidth; piece.style.display = ""; piece.offsetWidth;`); await sleep(400);
  const sky = `[...document.querySelector("#weather-icon").getAnimations({ subtree: true })]`;
  const at = await page.run(`return ${sky}.map((m) => m.currentTime)`); await sleep(600);
  ok("the weather icon moves, but only in the slow rhythm", await page.run(`const before = ${JSON.stringify(at)}, now = ${sky}; return now.length > 0 && now.every((m) => m.playState === "paused") && now.some((m, i) => m.currentTime !== before[i])`), JSON.stringify(await page.run(`const now = ${sky}; return now.map((m, i) => [m.animationName, m.playState, ${JSON.stringify(at)}[i], m.currentTime])`)));
  ok("back to today's order", (await page.run(measure)).order === "weather music github start+search+assistant+|+apps meters tray+status+notices+clock+desktop");
  // The bell: its hint, the dot and the number, the ringing only when something new comes, and the same width all the time.
  { const bell = (sign) => page.run(`${sign ? `fire("notices-sign", ${JSON.stringify(sign)}); ` : ""}const n = document.querySelector("#notices"), i = n.querySelector("i"), rings = n.classList.contains("rings"); await new Promise((r) => setTimeout(r, 1100)); return { title: n.title, name: n.ariaLabel, dot: getComputedStyle(i).opacity > 0.9, text: i.textContent, rings, width: n.offsetWidth }`);
    const seen = []; for (const sign of [null, { fresh: 0, total: 4, number: false }, { fresh: 2, total: 6, number: false }, { fresh: 2, total: 6, number: true }, { fresh: 130, total: 140, number: true }, { fresh: 0, total: 140, number: true }]) seen.push(await bell(sign));
    ok("the bell says how many, rings for new ones, and only a number makes it wider", seen.map(({ title, dot, text, rings }) => [title, dot, text, rings].join("|")).join("; ") === "Nie ma nowych powiadomień|false||false; Powiadomienia: 4|false||false; Powiadomienia: 2 nowe|true||true; Powiadomienia: 2 nowe|true|2|false; Powiadomienia: 130 nowych|true|99+|true; Powiadomienia: 140|false|99+|false" && seen.every((s, i) => s.width === (i > 2 ? 38 : 32) && s.name === s.title), JSON.stringify(seen)); }
  // Limits: switched on while running, new numbers, a click; then off again, so that the rest stays as it was.
  const parts = (limits) => page.run(`fire("parts", ${JSON.stringify({ ...all, limits })}); await new Promise((r) => setTimeout(r, 60))`);
  ok("limits are off until switched on", !(await page.run(measure)).order.includes("limits")); await parts(true);
  await page.run(`fire("limits", ${JSON.stringify(limits(41, 9))})`); const calm = await page.run(gauges); await page.run(`fire("limits", ${JSON.stringify(limits(95, 9))}); await new Promise((r) => setTimeout(r, 900))`); const full = await page.run(gauges);
  ok("limits follow the program, and a used up one says when it is back", calm.list[0]?.startsWith("claude|59|91") && full.list[0]?.startsWith("claude|5hot") && full.title.includes(clockOf(soon)), JSON.stringify([calm.list, full.list]));
  await click(".limits-isle"); const own = await last("open_popup"); ok("click opens: limits of one account", own?.name === "limits" && own.about === "claude", JSON.stringify(own));
  await page.run(`fire("limits", ${JSON.stringify(three({ apart: false }))})`); await click(".limits-isle"); const both = await last("open_popup"); ok("click opens: limits of all, when they are together", both?.name === "limits" && both.about === null, JSON.stringify(both)); await parts(false);
  // The same for OpenBot, which also changes its width with its text.
  const show = (openbot) => page.run(`fire("parts", ${JSON.stringify({ ...all, openbot, music: !openbot, github: !openbot })}); await new Promise((r) => setTimeout(r, 60))`), say = async (view) => (await page.run(`fire("openbot", ${JSON.stringify(view)}); await new Promise((r) => setTimeout(r, 300))`), page.run(robot));
  ok("OpenBot is off until switched on", !(await page.run(measure)).order.includes("openbot")); await show(true);
  const steps = [await say(botOf({ running: false })), await say(botOf()), await say(crew), await say(botOf({ running: false }))];
  ok("OpenBot follows the program", steps[0].dim && !steps[0].dot && steps[1].text === "OpenBot | Działa" && steps[1].dot && !steps[2].text && steps[2].faces === 3 && steps[3].text === "OpenBot | Wyłączony" && steps.every(({ cut }) => !cut), JSON.stringify(steps));
  await click("#openbot"); ok("click opens: openbot", (await last("open_popup"))?.name === "openbot");
  // Every face has its own conversation right by it, also from the strip of the bar above it, and nobody changes places when somebody starts working.
  { const far = (...states) => ({ ...doing(...states), installed: false, running: false, server: true }), at = () => page.run(`return [...document.querySelectorAll("#openbot .bot-face")].map((n) => { const b = n.getBoundingClientRect(); return [b.x, b.width, n.title.split(",")[0]]; })`), said = [];
    await say(far("ready", "ready", "ready")); const before = await at(); await say(far("ready", "ready", "working")); const after = await at();
    ok("faces keep their places when an agent starts working", JSON.stringify(before) === JSON.stringify(after) && before.length === 3, JSON.stringify(after));
    const top = await page.run(`return document.querySelector("#openbot").getBoundingClientRect().y + 2`);
    for (const [x, width] of after) for (const [px, py] of [[x + width / 2, top + 14], [x + width / 2, top], [x + width + 1, top + 14]]) { for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x: px, y: py, button: "left", clickCount: 1 }); await sleep(40); const { about, area } = await last("open_popup"); said.push([about, area.x === x && area.width === width]); }
    ok("a click by a face opens that agent, right there", said.map(([id, there]) => `${id} ${there}`).join() === ["Ada", "Bruno", "Celina"].flatMap((n) => Array(3).fill(`id-${n} true`)).join(), JSON.stringify(said)); }
  await show(false);
  await put("macos", {}, true); await page.send("Emulation.setDeviceMetricsOverride", { width: 1920, height: 32, screenWidth: 1920, screenHeight: 1440, deviceScaleFactor: 1, mobile: false }); await sleep(150);
  await check("switched to macos while running", page, ({ order }) => !order.includes("apps"));
  for (const [selector, name] of [["#weather", "weather"], ["#music-cover", "music"], ["#github", "github"], ["#toggle", "tray"], ["#status", "quick"], ["#notices", "notices"], ["#clock", "calendar"], ['[data-popup="start"]', "start"], ['[data-popup="search"]', "search"]]) {
    await click(selector); const sent = await last("open_popup");
    const inside = await page.run(`const n = document.querySelector('[data-popup="${name}"]').getBoundingClientRect(); return ${sent?.area?.x ?? -1} >= n.x - 1 && ${(sent?.area?.x ?? 0) + (sent?.area?.width ?? 0)} <= n.right + 1`);
    ok(`click opens: ${name}`, sent?.name === name && inside, JSON.stringify(sent?.area));
  }
  const y = await page.run(`const b = document.querySelector("#clock").getBoundingClientRect(); return [[b.x + 9, 0], [b.x + 9, 31]].map(([x, y]) => document.elementFromPoint(x, y)?.closest("[data-piece]")?.dataset.piece)`);
  ok("the very edge of the screen also hits a piece", y.every((name) => name === "clock"), y.join());
  await mouse("mouseWheel", "#music", { deltaX: 0, deltaY: -120 }); await mouse("mouseWheel", "#status", { deltaX: 0, deltaY: 120 }); await sleep(300);
  ok("the wheel turns the player and the computer", (await last("music_turn"))?.by > 0 && (await last("music_turn")).id === "a" && (await last("quick_set"))?.change.by < 0, JSON.stringify([await last("music_turn"), await last("quick_set")]));
  await page.shot("p-volume");
  await page.run(`fire("groups", ${JSON.stringify(groups(4, 0))}); await new Promise((r) => setTimeout(r, 100))`);
  ok("the title follows the program", (await page.run(`return document.querySelector("#title").innerText`)) === "Notatki");
  await page.run(`fire("groups", ${JSON.stringify(groups(4, 0).map((g) => ({ ...g, name: "Bardzo długa nazwa programu, która nigdzie się nie zmieści" })))}); await new Promise((r) => setTimeout(r, 100))`);
  await check("a long title", page, ({ widths }) => widths.title === 240);
  await page.run(`fire("groups", ${JSON.stringify(groups(4, -1))}); await new Promise((r) => setTimeout(r, 100))`);
  ok("nothing active, no title", !(await page.run(measure)).order.includes("title"));
  await page.run(`fire("github-news", ${JSON.stringify({ ...news, unread: 4, arrived: [{ ...news.latest, id: "a:2", kind: "opened", title: "Nowy wygląd paska w stylu macOS i układanie elementów", number: 52 }] })}); await new Promise((r) => setTimeout(r, 700))`);
  await check("news from GitHub", page, ({ widths }) => widths.github === 420);
  await put("macos", {}, false);
  ok("undocked programs come back", (await page.run(`return document.querySelectorAll("#apps .tile").length`)) === 4 && (await page.run(measure)).order.includes("apps"));
  await mouse("mouseMoved", "#apps .tile:nth-child(3)"); await sleep(60); await click("#apps .tile:nth-child(3)");
  const area = await page.run(`const { x, y, width, height } = document.querySelector("#apps .tile:nth-child(3)").getBoundingClientRect(); return { x, y, width, height }`);
  ok("hover and click on a program say where it is", [await last("hover_app"), await last("click_app")].every((sent) => sent?.target === "app-2" && Object.keys(area).every((k) => Math.abs(sent.area[k] - area[k]) < 1)), JSON.stringify(area));
  logs.push(...page.log);
  // When not all fit, those who are seen stay until somebody more urgent needs the place, and the one whose conversation is open keeps it.
  { const crew = (...states) => ({ ...doing(...states), installed: false, running: false, server: true }), free = Array(5).fill("ready"), names = [];
    const one = await open(2560, 48, { ...bot, style: made("dockyard", { widths: { openbot: 94 } }), openbot: crew(...free) }), see = async (name, payload) => { if (name) await one.run(`fire("${name}", ${JSON.stringify(payload)}); await new Promise((r) => setTimeout(r, 80))`); names.push((await one.run(robot)).tips.map((tip) => tip[0]).join("")); };
    await see(); await see("openbot-unread", ["id-Ewa"]); await one.run(`fire("openbot-about", "id-Ewa")`); await see("openbot-unread", []);
    await see("openbot", crew("ready", "ready", "working", "ready", "ready")); await see("openbot", crew("ready", "needsPerson", "working", "ready", "ready")); await see("openbot-about", null); await see("openbot", crew(...free));
    ok("faces that are seen stay until somebody more urgent comes, and the one talked to stays anyway", names.join() === "AB,AE,AE,CE,BE,BC,BC", names.join()); logs.push(...one.log); await one.close(); }
  // The gauges of the bar move to a new number in small steps, never past it, and stop exactly there. With animations turned off they jump.
  for (const reduced of [false, true]) {
    const one = await open(2560, 48, { parts: { limits: true }, limits: limits(41, 9) });
    await one.send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: reduced ? "reduce" : "no-preference" }] });
    const s = await one.run(`const cpu = document.querySelector("#meters .meter"), arc = document.querySelector("#limits .arc.session"), part = (n) => Number(n.style.getPropertyValue("--part")), seen = { cpu: [], number: [], arc: [], late: 0 }; const put = (list, value) => list.at(-1) !== value && list.push(value);
      answers.load_state = { ...answers.load_state, cpu: 70 }; fire("limits", ${JSON.stringify(limits(91, 9))}); const start = performance.now(); while (performance.now() - start < 3500 && (part(cpu) !== 70 || part(arc) !== 9 || seen.late++ < 20)) { put(seen.cpu, part(cpu)); put(seen.number, parseInt(cpu.querySelector("b").textContent)); put(seen.arc, part(arc)); await new Promise((r) => setTimeout(r, 8)); } return seen;`);
    const goes = (list, to) => list.at(-1) === to && list.every((v, i) => !i || Math.sign(v - list[i - 1]) === Math.sign(to - list[0])), steps = [s.cpu, s.arc].map((list) => list.length);
    ok(reduced ? "with animations turned off the gauges jump" : "the gauges move smoothly and stop at the number", goes(s.cpu, 70) && goes(s.number, 70) && goes(s.arc, 9) && steps.every((n) => (reduced ? n <= 2 : n > 7 && n < 24)), JSON.stringify(s)); logs.push(...one.log); await one.close();
  }
  // Lowering a strip from two lines of text to one changes the width of the meters.
  const strip = await open(1366, 40, { apps: 12 });
  for (const height of [48, 40]) await strip.run(`fire("look", ${JSON.stringify({ style: made("macos", { bar: { height } }), docked: false })}); await new Promise((r) => setTimeout(r, 150))`);
  await check("a strip lowered while running", strip);
  { // new numbers in fields made as narrow as they can be: the wallpaper stays in place
    const one = await open(2560, 48, { ...on, style: made("dockyard", { widths: { limits: 42 }, bar: { left: ["weather"], center: ["start", "search", "apps"], right: ["limits", "tray", "status", "clock"] } }), limits: three() });
    const calm = three(); calm.sources[0].usage = usage(41, 97); calm.sources[2].usage = usage(2, 36); await one.run(`fire("limits", ${JSON.stringify(calm)})`); await sleep(150);
    const now = await one.run(gauges); ok("new numbers in narrow fields keep the wallpaper in place", now.hints.length === 3 && now.drift < 1.5, JSON.stringify([now.hints, now.drift])); logs.push(...one.log); await one.close();
  }
  // After a restart the numbers come late, and until then nothing may stand elsewhere than before it.
  {
    const change = { widths: { limits: 130 }, bar: { height: 48, left: ["start", "title", "weather", "music"], center: ["apps"], right: ["github", "limits", "openbot", "tray", "search", "assistant", "status", "clock"] } };
    const page = await open(2560, 48, { parts: { limits: true, openbot: true, meters: false }, docked: true, style: made("macos", change), limits: two(4, 13, 27, 61), openbot: botOf() });
    const spots = `return JSON.stringify([...document.querySelectorAll("[data-piece]")].filter((n) => n.offsetWidth && getComputedStyle(n).visibility !== "hidden").map((n) => [n.dataset.piece, Math.round(n.getBoundingClientRect().left)]))`;
    await sleep(400); const before = await page.run(spots);
    await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `{ const ask = __TAURI__.core.invoke, bare = ${JSON.stringify({ limits_state: limitsOf([{ id: "claude", busy: true }, { id: "codex", busy: true }]), openbot_state: null })};
      __TAURI__.core.invoke = async (name, args) => { if (name in bare) return bare[name]; if (name === "weather" || name === "github_news") await new Promise((r) => (window["let_" + name] = r)); return ask(name, args); }; }` });
    await page.go("", 900); const early = await page.run(spots);
    await page.run(`let_weather(); let_github_news(); fire("limits", ${JSON.stringify(two(5, 13, 27, 61))}); fire("openbot", ${JSON.stringify(botOf())}); await new Promise((r) => setTimeout(r, 300))`); const late = await page.run(spots);
    ok("nothing moves after a restart", before.includes("limits") && before === early && early === late, before === early && early === late ? "" : `\n   ${before}\n   ${early}\n   ${late}`);
    await page.close();
  }
  // Numbers of the limits come after the bar is drawn, and on a low strip they are wider than the dash before them.
  const inside = `const b = document.querySelector("#limits"), r = b.getBoundingClientRect(), all = [...b.querySelectorAll(".account *, .sign")].map((n) => n.getBoundingClientRect()).filter((c) => c.width); const out = all.filter((c) => c.left < r.left - 0.5 || c.right > r.right + 0.5); return all.length > 0 && !out.length ? "in" : ["out", r.left, r.right, ...out.flatMap((c) => [c.left, c.right])].map(String).join(" ")`;
  for (const [base, height] of [["macos", 32], ["dockyard", 48]]) {
    const late = await open(2560, height, { ...on, limits: limitsOf([{ id: "claude", busy: true }]) }); await late.run(`fire("look", ${JSON.stringify({ style: made(base, { bar: { height } }), docked: false })}); await new Promise((r) => setTimeout(r, 200))`);
    const fits = [await late.run(inside)];
    for (const [session, week] of [[4, 9], [44, 62], [100, 100]]) fits.push(await late.run(`fire("limits", ${JSON.stringify(limitsOf([{ id: "claude", usage: usageOf({ used: session, resets: null }, { used: week, resets: null }) }]))}); await new Promise((r) => setTimeout(r, 150)); ${inside}`));
    fits.push(await late.run(`fire("limits", ${JSON.stringify(limitsOf([{ id: "claude", on: false, chosen: true }]))}); await new Promise((r) => setTimeout(r, 150)); ${inside}`));
    ok(`limits that come late stay inside, ${base}`, fits.every((one) => one === "in"), fits.join("; "));
  }
  // No forecast yet (an empty answer fails like a missing network): the bar does not ask to set a town that is already set, and soon tries again.
  const cold = await open(1920, 48, { offline: true }); const asked = () => cold.run(`return calls.filter(([n]) => n === "weather").length`);
  const before = await asked(); await sleep(5000);
  ok("without a forecast: a neutral text and a quick second try", (await cold.run(`return document.querySelector("#weather-text").textContent`)) === "Pogoda" && before === 1 && (await asked()) === 2, `${before} ${await asked()}`);
}
console.log(logs.filter((l) => !l.includes("favicon"))); end();
