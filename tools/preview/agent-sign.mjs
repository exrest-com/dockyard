// The assistant's mark: a sheet with all of them, choosing one in Dockyard Center, a picture in place of a drawing, and every place where it stands.
import fs from "node:fs"; import path from "node:path"; import { look, end, style, sleep } from "./preview.mjs"; import { all, centre } from "./computer.mjs";
let bad = 0;
const ok = (name, good, seen = "") => { if (!good) bad++; console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(seen)); };
const NAMES = ["buddy", "smile", "voice", "spark", "comet", "bubble", "pointer", "robot", "fluff", "kitty", "antenna", "flicker", "ball"], logs = [];
const looks = (agent, stamp = 0, app = "") => ({ style: style("dockyard"), docked: false, agent, agent_picture: { stamp, app } });
const svg = (shapes) => "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96">${shapes}</svg>`);
const plate = (color, inside = "") => svg(`<rect x="4" y="4" width="88" height="88" rx="20" fill="${color}"/>${inside}`), cross = svg('<path d="M0 0 96 96M96 0 0 96" stroke="#7fd3b0" stroke-width="14"/>');
const mine = svg('<circle cx="48" cy="48" r="48" fill="#5fb3a3"/><path d="M32 40v14M64 40v14" stroke="#fff" stroke-width="9" stroke-linecap="round"/>'), other = plate("#6d5bd0", '<circle cx="48" cy="48" r="20" fill="#fff"/>');
const bar = (...chosen) => ({ look: looks(...chosen), music_state: { track: null, player: false, starting: false }, github_news: { on: false, ready: true, unread: 0, arrived: [], latest: null }, panel_ready: { groups: [], shown: true, parts: { ...all }, status: { volume: 60, muted: false, network: "wifi", battery: null } } });
const resting = { messages: [], busy: false, shown: true, ask: null, options: { model: "sonnet", ask_first: true, trust_basic: true, allow_others: false, account: "" }, ready: true, problem: null, voice: null };
const MOVES = `const moves = () => document.getAnimations().filter((one) => one instanceof CSSAnimation && one.effect.target.closest?.(".orb") && one.playState === "running").length, rest = (ms = 60) => new Promise((r) => setTimeout(r, ms)), marks = () => [...document.querySelectorAll(".orb")].map((node) => node.dataset.mark ?? "").join();`;

for (const scheme of ["dark", "light"]) { // ---- the sheet ----
  const P = await look("island.html", { look: looks("buddy"), island_ready: [[], false], agent_state: resting }, "island", 900, NAMES.length * 58 + 34, scheme);
  await P.run(`document.head.append(Object.assign(document.createElement("style"), { textContent: 'body { display: block; padding: 12px 18px; overflow: hidden; background: var(--solid); } .r { display: flex; align-items: center; gap: 20px; height: 58px; } .r > b { width: 58px; } .r > span { display: flex; align-items: center; gap: 14px; padding: 8px 12px; border-radius: 12px; background: var(--raised); } .r .orb { transition: none; }' }));
    const { sample } = await import("/agent-sign.js"), box = (className, sizes, name, level) => { const node = document.createElement("span"); node.className = className; node.style.setProperty("--level", level ?? 0); for (const size of sizes) { const mark = sample(name); mark.style.setProperty("--size", size + "px"); node.append(mark); } return node; };
    document.body.replaceChildren(...${JSON.stringify(NAMES)}.map((name) => { const row = document.createElement("div"); row.className = "r"; row.append(Object.assign(document.createElement("b"), { textContent: name }), box("", [16, 20, 24, 44], name), box("working", [16, 20, 24, 44], name), box("listening", [20], name, 0), box("listening", [20, 24], name, .5), box("listening", [20, 24], name, 1)); return row; }));
    await new Promise((r) => setTimeout(r, 100)); for (const one of document.getAnimations()) { one.pause(); one.currentTime = 900; }`);
  await P.shot(`agent-sign-${scheme}`, { x: 0, y: 0, width: 900, height: NAMES.length * 58 + 34, scale: 2 }); logs.push(...P.log); await P.close();
}

{ // ---- the bar ----
  const answers = bar("comet");
  const P = await look("panel.html", answers, "panel-0", 1400, 60);
  const set = (agent) => P.run(`${MOVES} fire("look", ${JSON.stringify(looks(agent))}); await rest(); const node = document.querySelector("#assistant > .orb"), box = node.getBoundingClientRect(); return { now: node.dataset.mark, w: Math.round(box.width), h: Math.round(box.height), many: node.children.length, moves: moves() }`);
  for (const name of NAMES) {
    const s = await set(name); ok(`the bar shows ${name}, and it stands still`, s.now === name && s.w === s.h && s.w >= 18 && s.many === 1 && s.moves === 0, s);
    const w = await P.run(`${MOVES} document.querySelector("#assistant").classList.add("working"); await rest(); const now = moves(); document.querySelector("#assistant").classList.remove("working"); await rest(); return [now, moves()]`); ok("  working moves it, and then it stops", w[0] > 0 && w[1] === 0, w);
    await P.shot(`agent-bar-${name}`, { x: 560, y: 0, width: 280, height: 60, scale: 3 });
  }
  { const s = await set("hexagon"); ok("one from a newer version is the usual one", s.now === "buddy", s); }
  { await set("voice"); const s = await set(undefined); ok("and so is no answer about it", s.now === "buddy", s); }
  await P.calm(); { const s = await P.run(`${MOVES} document.querySelector("#assistant").classList.add("working"); await rest(150); return moves()`); ok("with animations turned off it stands still", s === 0, s); }
  logs.push(...P.log); await P.close();
}

// ---- a picture in place of a drawing ----
/** The program's side of the pictures. The page can change `pictures`. */
const pictures = (kept) => `(() => { const { core } = window.__TAURI__, rest = core.invoke; window.pictures = ${JSON.stringify(kept)}; core.invoke = async (name, args) => { if (name !== "agent_picture") return rest(name, args); calls.push([name, args]); await new Promise((r) => setTimeout(r, 30)); return pictures[args.mark] ?? null; }; })()`;
const withPictures = async (P, kept) => { await P.send("Page.addScriptToEvaluateOnNewDocument", { source: pictures(kept) }); await P.go(null, 700); };
{
  const P = await look("panel.html", bar("own", 3), "panel-0", 1400, 60);
  await P.send("Page.addScriptToEvaluateOnNewDocument", { source: `window.marksSeen = new Set(); new MutationObserver(() => document.querySelectorAll("#assistant > .orb").forEach((node) => marksSeen.add(node.dataset.mark ?? "empty"))).observe(document, { childList: true, subtree: true, attributes: true })` });
  await withPictures(P, { own: mine, app: other });
  const read = (first = "") => P.run(`${MOVES} ${first}; await rest(150); const node = document.querySelector("#assistant > .orb"), image = node.querySelector("img"), box = (image ?? node).getBoundingClientRect(); return { now: node.dataset.mark, src: image?.src, w: Math.round(box.width), h: Math.round(box.height), round: image && getComputedStyle(image).borderRadius, seen: [...marksSeen].join(), asked: calls.filter(([name]) => name === "agent_picture").length, moves: moves() }`);
  const see = (...args) => read(`fire("look", ${JSON.stringify(looks(...args))})`);
  { const s = await read(); ok("after a restart the picture is there at once, round, and nothing else flashes", s.now === "own" && s.src === mine && s.w === s.h && s.w >= 18 && s.round === "50%" && s.seen === "empty,own" && s.moves === 0 && s.asked === 1, s); }
  await P.shot("agent-bar-own", { x: 560, y: 0, width: 280, height: 60, scale: 3 });
  { const s = await P.run(`${MOVES} const button = document.querySelector("#assistant"); button.classList.add("working"); await rest(); const now = moves(); button.classList.remove("working"); await rest(); return [now, moves()]`); ok("  working moves it, and then it stops", s[0] === 1 && s[1] === 0, s); }
  { const s = await P.run(`const orb = document.querySelector("#assistant > .orb"), button = orb.parentNode; button.classList.add("listening"); orb.style.transition = "none"; const at = (level) => { button.style.setProperty("--level", level); return new DOMMatrix(getComputedStyle(orb).transform).a; }; const all = [at(0), at(1)]; button.classList.remove("listening"); button.style.removeProperty("--level"); return all`); ok("  the voice makes it grow", s[0] === 1 && s[1] > 1.2, s); }
  { const s = await read(`fire("look", ${JSON.stringify({ ...looks("own", 3), style: style("macos"), docked: true })})`); ok("another style keeps it and asks for nothing", s.now === "own" && s.src === mine && s.asked === 1, s); }
  { const s = await see("app", 4, "x"); ok("the icon of a program", s.now === "app" && s.src === other && s.asked === 2, s); }
  { const s = await read(`pictures.app = ${JSON.stringify(mine)}; fire("look", ${JSON.stringify(looks("app", 5, "y"))})`); ok("a new stamp brings the new one", s.src === mine && s.asked === 3, s); }
  { const s = await read(`pictures.app = null; fire("look", ${JSON.stringify(looks("app", 6, "y"))})`); ok("without a file the usual one comes back", s.now === "buddy" && !s.src, s); }
  { const s = await read(`pictures.own = "data:image/png;base64,AAAA"; fire("look", ${JSON.stringify(looks("own", 7))})`); ok("and with a broken one too", s.now === "buddy" && !s.src, s); }
  { const s = await read(`pictures.own = ${JSON.stringify(mine)}; fire("look", ${JSON.stringify(looks("own", 8))}); fire("look", ${JSON.stringify(looks("comet", 8))})`); ok("a late picture does not cover a newer choice", s.now === "comet", s); }
  { const s = await see("smile"); ok("and a drawing goes back in its place", s.now === "smile" && !s.src, s); }
  await see("own", 9); await P.calm(); { const s = await P.run(`${MOVES} document.querySelector("#assistant").classList.add("working"); await rest(150); return moves()`); ok("with animations turned off the picture stands still", s === 0, s); }
  logs.push(...P.log); await P.close();
}
for (const [file, label] of [["assistant.html", "assistant"], ["island.html", "island"]]) {
  const P = await look(file, { look: looks("own", 1), island_ready: [[], false], current_popup: label, agent_state: resting }, label, 420, 640); await withPictures(P, { own: mine });
  const s = await P.run(`${MOVES} const { createRun } = await import("/run.js"), run = createRun(); document.querySelector("#log")?.append(run.node); await rest(100); return [...document.querySelectorAll(".orb")].map((node) => [node.dataset.mark, Boolean(node.querySelector("img.photo"))].join())`);
  ok(`${label}: the picture stands everywhere`, s.length > 0 && s.every((one) => one === "own,true"), s);
  await P.run(`document.body.classList.add("shown", "working"); document.querySelector("#line")?.append("Otwieram Kalkulator"); await new Promise((r) => setTimeout(r, 400))`); await P.shot(`agent-own-in-${label}`); logs.push(...P.log); await P.close();
}

// ---- the conversation and the island ----
for (const [file, label] of [["assistant.html", "assistant"], ["island.html", "island"]]) {
  const P = await look(file, { look: looks("robot"), island_ready: [[], false], current_popup: label, agent_state: resting }, label, 420, 640);
  const s = await P.run(`${MOVES} const { createRun } = await import("/run.js"), run = createRun(); document.querySelector("#log")?.append(run.node); const first = marks(), still = moves(); fire("look", ${JSON.stringify(looks("smile"))}); await rest(); return { first, now: marks(), still }`);
  const same = (text, name) => text.length > 0 && text.split(",").every((one) => one === name);
  ok(`${label}: every mark follows the choice`, same(s.first, "robot") && same(s.now, "smile"), s);
  await P.run(`document.body.classList.add("shown", "working"); document.querySelector("#line")?.append("Otwieram Kalkulator"); await rest(400)`.replace("await rest", MOVES + " await rest")); await P.shot(`agent-in-${label}`);
  if (label === "assistant") {
    // The page must not show another mark before it knows which one was chosen.
    await P.send("Page.addScriptToEvaluateOnNewDocument", { source: `window.slow = { look: 250 }; window.marksSeen = new Set(); new MutationObserver(() => document.querySelectorAll("header > .orb").forEach((node) => marksSeen.add(node.dataset.mark ?? "empty"))).observe(document, { childList: true, subtree: true, attributes: true })` });
    await P.go(null, 700); const seen = await P.run(`return [...marksSeen]`); ok("nothing else flashes at the start", seen.join() === "empty,robot", seen);
  }
  logs.push(...P.log); await P.close();
}

const OPEN = `document.querySelectorAll(".section")[4].click(); for (let i = 0; i < 160 && !document.querySelector("#page .marks"); i++) await new Promise((r) => setTimeout(r, 50)); await new Promise((r) => setTimeout(r, 300))`;
{ // ---- choosing ----
  const P = await centre(); await P.run(OPEN);
  const state = () => P.run(`${MOVES} const picks = [...document.querySelectorAll(".mark-pick[data-pick]")], on = picks.filter((node) => node.ariaPressed === "true").map((node) => node.firstChild.dataset.mark), box = picks[0].parentNode.getBoundingClientRect(); return { all: picks.map((node) => node.firstChild.dataset.mark).join(), on: on.join(), said: picks.every((node) => node.textContent && !node.title), fits: picks.every((node) => node.scrollWidth <= node.clientWidth && node.getBoundingClientRect().right <= box.right), moves: moves(), preview: document.querySelector('.bit[data-part="assistant"] .orb, [data-piece="assistant"] .orb')?.dataset.mark }`);
  const first = await state(); ok("all are there with their names, and the usual one is chosen", first.all === NAMES.join() && first.on === "buddy" && first.said && first.fits && first.moves === 0 && first.preview === "buddy", first);
  const sent = await P.run(`document.querySelectorAll(".mark-pick")[4].click(); await new Promise((r) => setTimeout(r, 60)); return calls.filter(([name]) => name === "agent_sign").map(([, args]) => args.mark)`); ok("a click sends the choice", sent.join() === "comet", sent);
  await P.run(`fire("look", ${JSON.stringify(looks("comet"))}); await new Promise((r) => setTimeout(r, 80))`); const then = await state(); ok("the row and the preview follow, the samples stay", then.on === "comet" && then.preview === "comet" && then.all === NAMES.join(), then);
  const keys = await P.run(`document.querySelectorAll(".mark-pick")[1].focus(); return document.activeElement.textContent`); ok("they can be reached with the keyboard", keys.length > 0, keys);
  await P.shot("agent-choice"); logs.push(...P.log);
  const why = await P.run(`window.refuse = { agent_sign: "Nie udało się zapisać ustawień." }; document.querySelectorAll(".mark-pick")[2].click(); await new Promise((r) => setTimeout(r, 80)); return document.getElementById("note").textContent`); ok("a refusal says why", why.startsWith("Nie udało się"), why);
}

{ // ---- choosing a picture ----
  const APPS = [["OpenBot", "a!openbot", plate("#2c6e8f")], ["Grok Bot", "a!grok", plate("#17171a", '<path d="M30 66 66 30" stroke="#fff" stroke-width="10"/>')], ["Claude", "a!claude", cross]].map(([name, target, icon]) => ({ name, target, icon }));
  const P = await centre(undefined, { more: { agent_apps: APPS }, height: 900 }); await P.send("Page.addScriptToEvaluateOnNewDocument", { source: pictures({}) }); await P.go(null, 700); await P.run(OPEN);
  const HELP = `const rest = (ms = 250) => new Promise((r) => setTimeout(r, ms)), last = () => calls.filter(([name]) => name === "agent_own").at(-1)?.[1], note = () => document.getElementById("note").textContent;
    const measure = async (uri) => { const image = Object.assign(new Image(), { src: uri }); await image.decode(); const c = Object.assign(document.createElement("canvas"), { width: 96, height: 96 }), p = c.getContext("2d", { willReadFrequently: true }); p.drawImage(image, 0, 0); const at = (x, y) => [...p.getImageData(x, y, 1, 1).data]; let outside = 0; const { data } = p.getImageData(0, 0, 96, 96); for (let y = 0; y < 96; y++) for (let x = 0; x < 96; x++) if (Math.hypot(x - 47.5, y - 47.5) > 49 && data[(y * 96 + x) * 4 + 3] > 60) outside++; return { png: uri.startsWith("data:image/png;base64,"), size: [image.width, image.height].join(), middle: at(48, 48), top: at(48, 2), left: at(2, 48), outside }; };`;
  const state = () => P.run(`${HELP} const seen = [...document.querySelectorAll(".marks-all .mark-pick")].filter((node) => node.offsetParent), panel = document.querySelector(".marks-all").getBoundingClientRect(); return { names: seen.slice(${NAMES.length}).map((node) => node.textContent).join(), on: seen.filter((node) => node.ariaPressed === "true").map((node) => node.textContent).join(), fits: seen.every((node) => node.scrollWidth <= node.clientWidth && node.getBoundingClientRect().right <= panel.right), drop: [...document.querySelectorAll(".marks .quiet")].some((node) => node.offsetParent), heads: [...document.querySelectorAll(".marks-all h3")].filter((node) => node.offsetParent).length }`);
  { const s = await state(); ok("programs of this computer stand under the drawings, and a place for a picture", s.names === "OpenBot,Grok Bot,Claude,Wybierz plik" && s.on === "Kumpel" && s.fits && !s.drop && s.heads === 2, s); }
  const pressed = await P.run(`${HELP} const tile = (name) => [...document.querySelectorAll(".mark-pick")].find((node) => node.textContent === name); tile("Grok Bot").click(); await rest(60); const grok = last(); tile("Claude").click(); await rest(60); return { source: grok.source, full: await measure(grok.image), glyph: await measure(last().image) }`);
  ok("a click takes the icon, and a full one reaches the edge of the circle", pressed.source === "a!grok" && pressed.full.png && pressed.full.size === "96,96" && pressed.full.top[3] === 255 && pressed.full.left[3] === 255, pressed);
  const white = await P.run(`${HELP} const { rounded } = await import("/center-marks.js"), image = Object.assign(new Image(), { src: ${JSON.stringify(cross.replaceAll("7fd3b0", "ffffff"))} }); await image.decode(); return measure(rounded(image))`); ok("a white one gets a dark circle, so it is seen on light glass too", white.top[3] === 255 && white.top[0] < 60 && white.middle[0] === 255 && white.outside === 0, white);
  ok("a sign without a background fits in the circle whole", pressed.glyph.outside === 0 && pressed.glyph.middle[3] === 255, pressed.glyph);
  { await P.run(`pictures.app = ${JSON.stringify(other)}; fire("look", ${JSON.stringify(looks("app", 1, "a!grok"))}); await new Promise((r) => setTimeout(r, 200))`); const s = await state(); ok("the chosen program is marked", s.on === "Grok Bot" && s.names.split(",").length === 4, s); }
  { await P.run(`fire("look", ${JSON.stringify(looks("app", 2, "a!gone"))}); await new Promise((r) => setTimeout(r, 200))`); const s = await state(); ok("the icon of a program that is gone stays to be seen", s.on === "Z programu" && s.names.split(",").length === 5, s); }
  // The file goes in the way a person's choice does.
  const folder = path.resolve(".preview/agent"); fs.mkdirSync(folder, { recursive: true }); const put = (name, text) => { const file = path.join(folder, name); fs.writeFileSync(file, text); return file; };
  const give = async (file) => { const { result: { root } } = await P.send("DOM.getDocument"); const { result: { nodeId } } = await P.send("DOM.querySelector", { nodeId: root.nodeId, selector: '.marks [type="file"]' }); await P.send("DOM.setFileInputFiles", { nodeId, files: [file] }); await sleep(400); };
  await give(put("wide.svg", '<svg xmlns="http://www.w3.org/2000/svg" width="400" height="200"><rect width="400" height="200" fill="red"/></svg>'));
  { const s = await P.run(`${HELP} const { image, source } = last(); return { source, ...(await measure(image)) }`); ok("a file fills the circle and keeps its background", s.source === null && s.size === "96,96" && s.middle.join() === "255,0,0,255" && s.top.join() === "255,0,0,255", s); }
  const many = await P.run(`return calls.filter(([name]) => name === "agent_own").length`);
  await give(put("broken.png", "not a picture")); { const s = await P.run(`${HELP} return [note(), calls.filter(([name]) => name === "agent_own").length]`); ok("a broken file says so and sends nothing", s[0].startsWith("Nie udało się odczytać") && s[1] === many, s); }
  await give(put("empty.svg", '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"/>')); { const s = await P.run(`${HELP} return [note(), calls.filter(([name]) => name === "agent_own").length]`); ok("and so does an empty one", s[0] === "Ten obrazek jest pusty." && s[1] === many, s); }
  fs.rmSync(folder, { recursive: true });
  const pasted = await P.run(`${HELP} const c = Object.assign(document.createElement("canvas"), { width: 300, height: 200 }), p = c.getContext("2d"); p.fillStyle = "#1c1c1e"; p.fillRect(0, 0, 300, 200); p.fillStyle = "#e08a4f"; p.beginPath(); p.arc(150, 110, 50, 0, 7); p.fill(); p.fillRect(144, 30, 12, 40); const blob = await new Promise((r) => c.toBlob(r)); const paste = async (file) => { const data = new DataTransfer(); if (file) data.items.add(new File([file], "a.png", { type: "image/png" })); else data.setData("text/plain", "x"); dispatchEvent(new ClipboardEvent("paste", { clipboardData: data })); await rest(); }; await paste(blob); const seen = await measure(last().image), before = calls.length; await paste(null); return { ...seen, said: note() }`);
  ok("a pasted screenshot loses its background and the figure fits whole, with what stands on its head", pasted.middle[0] > 200 && pasted.outside === 0 && pasted.top[3] > 200 && pasted.left[3] < 60, pasted); ok("text in the clipboard is not a picture", pasted.said === "W schowku nie ma obrazka.", pasted.said);
  await P.run(`pictures.own = ${JSON.stringify(mine)}; fire("look", ${JSON.stringify(looks("own", 5, "a!grok"))}); await new Promise((r) => setTimeout(r, 200)); document.querySelector(".marks-all").scrollIntoView({ block: "center" })`);
  { const s = await state(); ok("an own picture gets its tile and can be removed", s.on === "Obrazek" && s.drop && s.fits, s); } await sleep(250); await P.shot("agent-choice-own");
  { const s = await P.run(`${HELP} [...document.querySelectorAll(".marks .quiet")].at(-1).click(); await rest(60); const sent = last(); pictures.own = null; fire("look", ${JSON.stringify(looks("buddy", 6, "a!grok"))}); await rest(); return { sent, focus: document.activeElement.className }`), after = await state(); ok("removing it brings Buddy back", s.sent.image === null && s.sent.source === null && s.focus.includes("add") && after.on === "Kumpel" && !after.drop && after.names === "OpenBot,Grok Bot,Claude,Wybierz plik", [s, after]); }
  { const s = await P.run(`${HELP} window.refuse = { agent_own: "Nie udało się zapisać obrazka." }; document.querySelector('[data-target="a!openbot"]').click(); await rest(80); return note()`); ok("a refusal is said here too", s.startsWith("Nie udało się zapisać"), s); }
  logs.push(...P.log); await P.close();
}
console.log(logs.filter((line) => !line.includes("favicon")));
if (bad) process.exitCode = 1;
end();
