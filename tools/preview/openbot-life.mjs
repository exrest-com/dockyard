// The agents of OpenBot come alive (ui/openbot-life.js): they blink, look around and hop, but only while somebody can see them.
// The pictures in layers are made up here, the way src/openbot/folder.rs gives them to a page.
import { end, look, sleep, style } from "./preview.mjs"; import { agentOf, all, answers as centerOf, botOf } from "./computer.mjs";
const ok = (name, good, seen = "") => { console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(seen)); if (!good) process.exitCode = 1; };
const logs = [], done = async (page) => { logs.push(...page.log.filter((line) => !line.includes("favicon"))); await page.close(); };
const draw = (inside) => "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">${inside}</svg>`);
const eyes = (height) => draw(`<g fill="#fff"><rect x="9" y="${16 - height / 2}" width="4" height="${height}" rx="2"/><rect x="19" y="${16 - height / 2}" width="4" height="${height}" rx="2"/></g>`);
const layers = (color, ...moods) => ({ body: draw(`<rect x="2" y="2" width="28" height="28" rx="10" fill="${color}"/>`), at: [50, 50], eyes: Object.fromEntries([["usual", eyes(6)], ...moods.map((mood) => [mood, eyes(9)])]) });
const faces = { "id-Ada": layers("#d0607a"), "id-Bruno": layers("#d9a23c", "working", "happy"), "id-Celina": layers("#7a58d6", "waiting"), "id-Darek": draw(`<circle cx="16" cy="16" r="14" fill="#5fb3a3"/>`) };
const crew = (...states) => botOf({ installed: false, version: null, running: false, server: true, agents: ["Ada", "Bruno", "Celina", "Darek", "Ewa"].map((name, i) => ({ ...agentOf(name), status: i in states ? states[i] : "ready" })) });
const answers = { panel_ready: { groups: [], shown: true, parts: { ...all, openbot: true, music: false, github: false }, status: { volume: 60, muted: false, network: "wifi", battery: null, charging: false } }, weather: null, music_state: { starting: false, track: null }, music_volume: null, github_news: { on: false, ready: false, trouble: null, unread: 0, arrived: [], latest: null },
  limits_state: null, notices_sign: { fresh: 0, total: 0, number: false }, calendars_state: null, calendar_events: [], load_state: null, agent_state: null, openbot_unread: [], openbot_faces: faces, openbot_state: crew("ready", "working", "needsPerson"), look: { style: style("dockyard"), docked: false } };
/** `watch` looks for `ms` at how each agent moves. `writes` counts every change of a style in the faces, so it is 0 only when nothing happens at all. */
const TOOLS = `const rest = (ms) => new Promise((r) => setTimeout(r, ms)), box = document.querySelector(window.BOX ?? "#openbot"), agent = (name) => box.querySelector('.bot-face[data-agent="id-' + name + '"]');
  const mood = (name) => [...agent(name).querySelectorAll(".bot-gaze img")].filter((n) => n.checkVisibility()).map((n) => n.dataset.mood).join();
  async function watch(ms) { const found = {}; let writes = 0; const eye = new MutationObserver((list) => (writes += list.filter(({ target }) => target.closest(".bot-face")).length)); eye.observe(box, { subtree: true, attributes: true, attributeFilter: ["style"] });
    for (const until = performance.now() + ms; performance.now() < until; await rest(30)) for (const n of box.querySelectorAll(".bot-face")) { const s = (found[n.dataset.agent.slice(3)] ??= { body: new Set(), eyes: new Set() }); s.body.add(n.querySelector(".bot-figure").style.transform); s.eyes.add(n.querySelector(".bot-gaze")?.style.transform ?? "none"); }
    eye.disconnect(); return { writes, agents: Object.fromEntries(Object.entries(found).map(([name, { body, eyes }]) => [name, { body: body.size, eyes: eyes.size, blinked: [...eyes].some((one) => / scaleY\\((0|0\\.\\d+)\\)/.test(one)) }])) }; }\n`;

/* ---- the bar ---- */
const page = await look("theme.css", answers, "panel-0", 1400, 48), run = (code) => page.run(TOOLS + code);
await page.send("Emulation.setDeviceMetricsOverride", { width: 1400, height: 48, screenWidth: 1400, screenHeight: 1440, deviceScaleFactor: 1, mobile: false });
await page.go(`http://127.0.0.1:${process.env.PREVIEW_PORT ?? 9555}/panel.html`, 500);
{ const s = await run(`return watch(6000)`), { Ada, Bruno, Celina, Darek, Ewa } = s.agents;
  ok("agents move as soon as the bar is there", [Ada, Bruno, Ewa].every(({ eyes }) => eyes > 2), s);
  ok("the one who works nods and the one who waits hops", Bruno.body > 2 && Celina.body > 2, s);
  ok("a picture without eyes moves as a whole", Darek.body > 2 && Darek.eyes === 1, s);
  const blinked = (one) => Object.values(one.agents).some(({ blinked }) => blinked), more = blinked(s) ? s : await run(`return watch(6000)`); ok("they blink", blinked(more), more); } // by chance nobody may blink for six seconds
{ const s = await run(`return ["Ada", "Bruno", "Celina"].map(mood)`); ok("eyes follow the mood, and without such a picture the usual ones stay", s.join() === "usual,working,waiting", s); }
{ const places = `[...box.querySelectorAll(".bot-face")].map((n) => { const b = n.getBoundingClientRect(); return [b.x, b.y, b.width].join() }).join(" ")`;
  const s = await run(`const seen = new Set(); for (let i = 0; i < 40; i++) { seen.add(${places}); await rest(30); } return [...seen]`); ok("moving changes nobody's place", s.length === 1, s); }
{ const s = await run(`fire("openbot", ${JSON.stringify(crew("ready", "ready", "needsPerson"))}); await rest(700); const glad = mood("Bruno"); const now = await watch(1600); await rest(3400); return { glad, now, later: mood("Bruno") }`);
  ok("who has finished is glad for a while", s.glad === "happy" && s.now.agents.Bruno.body > 2 && s.later === "usual", s); }
{ const s = await run(`fire("openbot", ${JSON.stringify(crew("working", "working"))}); await rest(600); fire("openbot", ${JSON.stringify({ ...crew(null, null), trouble: "away" })}); await rest(600); return mood("Bruno")`); ok("nobody is glad only because the server went silent", s === "usual", s); }
{ const [x, y] = await run(`const b = agent("Celina").getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]`);
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }); await sleep(500);
  const s = await run(`const side = (name) => Number(agent(name).querySelector(".bot-gaze").style.transform.match(/translate\\((-?[\\d.]+)/)?.[1] ?? 0); return [side("Ada"), side("Ewa")]`); ok("eyes follow the pointer", s[0] > 0 && s[1] < 0, s);
  await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 1390, y: 24 }); await sleep(100); }
{ const parts = (openbot) => JSON.stringify({ ...answers.panel_ready.parts, openbot }), s = await run(`fire("parts", ${parts(false)}); await rest(300); const off = await watch(1500); fire("parts", ${parts(true)}); const on = await watch(3500); fire("shown", false); await rest(200); const hidden = await watch(1500); fire("shown", true); const back = await watch(3500); return [off, on, hidden, back].map(({ writes }) => writes)`);
  ok("nothing moves while the widget or the bar is hidden, and it comes back", !s[0] && s[1] > 5 && !s[2] && s[3] > 5, s); }
// The pointer at the very edge of the screen, while most of the agents do not fit on the bar. They come on it later and have to be alive.
{ await run(`fire("look", ${JSON.stringify({ style: { ...answers.look.style, widths: { ...answers.look.style.widths, openbot: 70 } }, docked: false })}); await rest(400)`); const few = await run(`return [...box.querySelectorAll(".bot-face")].filter((one) => one.hidden).length`);
  await run(`const x = box.getBoundingClientRect().x + 20; for (const more of [0, 1]) { box.dispatchEvent(new PointerEvent("pointermove", { clientX: x + more, clientY: 0, bubbles: true })); await rest(120); } box.dispatchEvent(new PointerEvent("pointerleave"))`);
  const s = await run(`fire("look", ${JSON.stringify(answers.look)}); await rest(400); return watch(6000)`); ok("who did not fit moves the eyes after coming back", few > 1 && ["Ada", "Bruno", "Celina", "Ewa"].every((name) => s.agents[name].eyes > 2), { few, ...s }); }
{ const s = await run(`box.classList.add("gone"); await rest(1500); const off = await watch(1000); dispatchEvent(new Event("resize")); fire("parts", ${JSON.stringify({ ...answers.panel_ready.parts, clock: true })}); await rest(100); return { off: off.writes, gone: box.classList.contains("gone"), on: (await watch(3500)).writes }`); ok("the widget comes back when there is room for it again", !s.off && !s.gone && s.on > 5, s); }
await page.shot("openbot-life");
{ await page.calm(); const s = await run(`await rest(300); return { still: await watch(1500), left: [...box.querySelectorAll(".bot-figure, .bot-gaze")].map((n) => n.style.transform).filter(Boolean) }`); ok("animations turned off: nobody moves and nobody stays half way", !s.still.writes && !s.left.length, s); }
await done(page);

/* ---- the pop-up with the list ---- */
{ const popup = await look("theme.css", { ...answers, current_popup: "openbot", popup_corner: [300, 0], install_state: [] }, "openbot", 356, 580);
  await popup.go(`http://127.0.0.1:${process.env.PREVIEW_PORT ?? 9555}/openbot.html`, 500);
  const s = await popup.run(`window.BOX = "#list"; ${TOOLS} const open = await watch(3500); fire("popup-closed", "openbot"); fire("popup-hide", "openbot"); return { open, moods: ["Bruno", "Celina"].map(mood) }`);
  const old = await popup.run(`window.BOX = "#list"; ${TOOLS} fire("close"); await rest(400); fire("openbot", ${JSON.stringify(crew("ready", "ready", "needsPerson"))}); await rest(100); fire("popup", { name: "openbot" }); fire("open"); await rest(900); return { seen: box.checkVisibility(), mood: mood("Bruno") }`); ok("work finished while nobody looked is not news", old.mood === "usual", old);
  ok("agents move in the pop-up too", Object.values(s.open.agents).length === 5 && Object.values(s.open.agents).every(({ body, eyes }) => body > 1 || eyes > 1) && s.moods.join() === "working,waiting", s); await done(popup); }
/* ---- Dockyard Center ---- */
{ const center = await look("theme.css", { ...centerOf(all), openbot_state: answers.openbot_state, openbot_faces: faces, openbot_notices_state: true }, "center-window", 748, 700); await center.go(`http://127.0.0.1:${process.env.PREVIEW_PORT ?? 9555}/center.html`, 400);
  const s = await center.run(`document.querySelectorAll(".section")[2].click(); await new Promise((r) => setTimeout(r, 350)); [...document.querySelectorAll('[role="tab"]')].find((n) => n.textContent.trim() === "OpenBot" && n.checkVisibility()).click(); await new Promise((r) => setTimeout(r, 350)); window.BOX = ".faces-grid"; ${TOOLS} document.querySelector(".faces-look").scrollIntoView({ block: "end" }); const live = await watch(3500);
    const clean = [...box.querySelectorAll(".bot-figure, .bot-gaze")].every((n) => { const { backgroundColor, boxShadow, padding, borderRadius } = getComputedStyle(n); return backgroundColor === "rgba(0, 0, 0, 0)" && boxShadow === "none" && padding === "0px" && borderRadius === "0px"; });
    const scroller = [...document.querySelectorAll("*")].find((n) => n.scrollTop > 0); scroller && (scroller.scrollTop = 0); await rest(300); const away = box.getBoundingClientRect().top > innerHeight; return { live, clean, away, still: away ? (await watch(1000)).writes : 0 }`);
  await center.shot("openbot-life-center"); ok("agents move in Dockyard Center, with nothing else over them", s.live.writes > 5 && s.clean, s); ok("and rest when scrolled away", s.away && !s.still, s); await done(center); }
console.log("errors", logs); end();
