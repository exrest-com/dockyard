// The Start button's picture: choosing it in the Wygląd section, an own picture from the disk, and the bar in both looks.
import fs from "node:fs"; import path from "node:path";
import { look, end, style, sleep } from "./preview.mjs"; import { all, centre } from "./computer.mjs";
let bad = 0;
const ok = (name, good, seen = "") => { if (!good) bad++; console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(seen)); };
const mine = "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40"><circle cx="20" cy="20" r="18" fill="#f4a259"/><path d="M12 20l6 6 11-12" fill="none" stroke="#fff" stroke-width="4"/></svg>');
const logs = [];

// ---- the bar ----
const looks = { islands: { style: style("dockyard"), docked: false }, strip: { style: style("macos"), docked: true } };
const P = await look("panel.html", { look: looks.islands, start_picture: mine, music_state: { track: null, player: false, starting: false }, github_news: { on: false, ready: true, unread: 0, arrived: [], latest: null }, panel_ready: { groups: [], shown: true, parts: { ...all }, status: { volume: 60, muted: false, network: "wifi", battery: null } } }, "panel-0", 1400, 60);
const shown = () => P.run(`await new Promise((r) => setTimeout(r, 80)); const s = document.querySelector('[data-piece="start"] > *'), b = s?.getBoundingClientRect(); return s && { name: s.getAttribute("class"), w: Math.round(b.width), many: s.parentNode.children.length }`);
const set = (kind, sign) => P.run(`fire("look", ${JSON.stringify({ ...looks[kind], sign })})`);
{ const s = await shown(); ok("without a choice the islands have windows", s?.name === "sign windows" && s.many === 1, s); }
await set("strip"); { const s = await shown(); ok("and the strip has the program's own mark", s.name === "sign dockyard", s); }
for (const mark of ["dockyard", "windows", "apple", "dots", "rocket"]) { await set("strip", { mark, stamp: 0 }); const s = await shown(); ok(`the bar shows: ${mark}`, s.name === `sign ${mark}` && s.w >= 18, s); await P.shot(`start-${mark}`, { x: 0, y: 0, width: 200, height: 32, scale: 3 }); }
await set("islands", { mark: "own", stamp: 1 }); { const s = await shown(); ok("and an own picture", s.name === "sign mine" && s.w >= 18 && s.w <= 24, s); } await P.shot("start-own", { x: 0, y: 0, width: 1400, height: 60 });
logs.push(...P.log);

// ---- choosing ----
const layout = `[...document.querySelectorAll(".heading .chips button")].find((n) => n.textContent === "Układ").click();`;
const C = await centre(); await C.run(layout); await sleep(300);
const press = (what) => C.run(`document.querySelector('.signs ${what}').click(); await new Promise((r) => setTimeout(r, 60)); return calls.filter(([n]) => n.startsWith("start_") && n !== "start_picture").at(-1)`);
const fitting = `const row = document.querySelector(".signs"), r = row.getBoundingClientRect(), p = row.closest(".panel").getBoundingClientRect(); return { inside: r.right <= p.right && r.left >= p.left && row.previousElementSibling.getBoundingClientRect().right <= r.left && row.previousElementSibling.scrollWidth <= row.previousElementSibling.clientWidth, picks: [...row.querySelectorAll(".sign-pick")].filter((n) => n.offsetParent).length, now: row.querySelector('[aria-pressed="true"]')?.textContent, mark: row.querySelector('[aria-pressed="true"]')?.dataset.mark }`, fits = await C.run(fitting);
ok("the row fits, and the style decides at first", fits.inside && fits.picks === 6 && fits.now === "Ze stylu", fits);
{ const s = await press('[data-mark="apple"]'); ok("a click chooses", s?.[0] === "start_sign" && s[1].mark === "apple", s); }
await C.run(`fire("look", ${JSON.stringify({ ...looks.islands, sign: { mark: "apple", stamp: 0 } })}); await new Promise((r) => setTimeout(r, 80))`);
{ const s = await C.run(`return [document.querySelector('.bit[data-piece="start"] > .sign').getAttribute("class"), document.querySelector('.signs [aria-pressed="true"]').dataset.mark]`); ok("the preview and the row follow", s.join() === "sign apple,apple", s); }
await C.run(`document.querySelector(".signs").scrollIntoView({ block: "center" })`); await sleep(150); await C.shot("start-choice");
// The file goes in the way a person's choice does.
const folder = path.resolve(".preview/start"); fs.mkdirSync(folder, { recursive: true });
const wide = path.join(folder, "wide.svg"), broken = path.join(folder, "broken.png");
fs.writeFileSync(wide, '<svg xmlns="http://www.w3.org/2000/svg" width="400" height="200"><rect width="400" height="200" fill="red"/></svg>'); fs.writeFileSync(broken, "not a picture");
const give = async (file) => { const { result: { root } } = await C.send("DOM.getDocument"); const { result: { nodeId } } = await C.send("DOM.querySelector", { nodeId: root.nodeId, selector: '.signs [type="file"]' }); await C.send("DOM.setFileInputFiles", { nodeId, files: [file] }); await sleep(350); };
await give(wide);
const sent = await C.run(`const last = calls.filter(([n]) => n === "start_own").at(-1)?.[1].image; if (!last) return null; const i = new Image(); i.src = last; await i.decode(); const c = Object.assign(document.createElement("canvas"), { width: 96, height: 96 }), p = c.getContext("2d", { willReadFrequently: true }); p.drawImage(i, 0, 0); return { png: last.startsWith("data:image/png;base64,"), size: [i.width, i.height], middle: [...p.getImageData(48, 48, 1, 1).data], edge: [...p.getImageData(48, 10, 1, 1).data] }`);
ok("an own picture is made smaller and keeps its shape", sent?.png && sent.size.join() === "96,96" && sent.middle.join() === "255,0,0,255" && sent.edge[3] === 0, sent);
await give(broken); { const s = await C.run(`return [document.querySelector("#note").textContent, calls.filter(([n]) => n === "start_own").length]`); ok("a broken file says so and sends nothing", s[0].startsWith("Nie udało się odczytać") && s[1] === 1, s); }
fs.rmSync(folder, { recursive: true });
logs.push(...C.log);
// With an own picture already on the disk.
const D = await centre(undefined, { more: { start_picture: mine } }); await D.run(layout);
await D.run(`fire("look", ${JSON.stringify({ ...looks.islands, sign: { mark: "own", stamp: 7 } })}); await new Promise((r) => setTimeout(r, 120))`);
const more = await D.run(fitting); ok("the row still fits with an own picture, and it is the chosen one", more.inside && more.picks === 7 && more.mark === "own", more);
{ const s = await D.run(`return [document.querySelector('.bit[data-piece="start"] > *').className, document.querySelector('.signs [data-mark="own"] img')?.naturalWidth > 0]`); ok("and stands in the preview", s[0] === "sign mine" && s[1], s); }
await D.run(`document.querySelector(".signs").scrollIntoView({ block: "center" })`); await sleep(150); await D.shot("start-choice-own"); logs.push(...D.log);
console.log(logs.filter((l) => !l.includes("favicon")));
if (bad) process.exitCode = 1;
end();
