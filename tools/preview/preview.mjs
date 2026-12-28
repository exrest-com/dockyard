// Looks at the pages from ui/ in a windowless browser, with a fake program. Run it from the main project folder.
// Texts that look Polish in these scripts are what the interface shows, or what the program would answer.
import http from "node:http"; import fs from "node:fs"; import path from "node:path"; import { spawn } from "node:child_process";
const OUT = path.resolve(".preview"); fs.mkdirSync(OUT, { recursive: true }); const UI = path.resolve("ui");
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const asked = new Map(); // what a browser was told and has not answered yet, and since when
const waiting = () => [...asked.values()].map(({ method, since }) => `${method} for ${Math.round((Date.now() - since) / 1000)} s`).slice(0, 5).join(", ") || "nothing from the browser";
setTimeout(() => { console.log(`TIME LIMIT, waiting for ${waiting()}`); process.exit(1); }, Number(process.env.PREVIEW_LIMIT ?? 58) * 1000).unref();
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };
const PORT = Number(process.env.PREVIEW_PORT ?? 9555); // two previews at once need different ports
const server = http.createServer((q, a) => { const f = path.join(UI, q.url.split("?")[0]); if (!f.startsWith(UI) || !fs.existsSync(f)) return a.writeHead(404).end(); a.writeHead(200, { "content-type": types[path.extname(f)] ?? "application/octet-stream" }).end(fs.readFileSync(f)); }).listen(PORT, "127.0.0.1");
/** While the browser of the previous preview is still closing, a new one on the same profile ends at once, so it is started again. */
let edge, over = false;
function browse() {
  edge = spawn("C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", ["--headless=new", `--remote-debugging-port=${PORT + 1}`, `--user-data-dir=${path.join(OUT, `profile-${PORT}`)}`, "--no-first-run", "--hide-scrollbars", "--force-prefers-color-scheme=dark", "about:blank"], { stdio: "ignore" });
  edge.on("exit", () => over || setTimeout(browse, 250));
}
browse();
process.on("exit", () => { over = true; edge.kill(); }); // also after the time limit, or it would stay and take the next preview's place
const wall = "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="960" height="540"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#3b2a4a"/><stop offset=".5" stop-color="#8a6b5a"/><stop offset="1" stop-color="#c9a58c"/></linearGradient></defs><rect width="960" height="540" fill="url(#g)"/></svg>');
export const style = (id) => JSON.parse(fs.readFileSync(path.resolve(`styles/${id}.json`), "utf8"));
const mock = (answers, label) => `(() => { const on = {}; const answers = ${JSON.stringify(answers)}; window.calls = []; window.LANGUAGE = ${JSON.stringify(process.env.PREVIEW_LANG ?? "pl")};
 window.answers = answers; // a check can change what the made-up program says next
 window.fire = (name, payload) => (on[name] ?? []).forEach((f) => f({ payload }));
 window.__TAURI_INTERNALS__ = { metadata: { currentWindow: { label: ${JSON.stringify(label)} } } };
 window.__TAURI__ = { core: { invoke: async (name, args) => { calls.push([name, args]); if (name === "github_look") { const l = args.look; const hit = (answers.looks ?? []).find(({ look }) => ["what", "path", "number", "sha", "id", "job"].every((k) => (look[k] || "") === (l[k] || ""))); if (!hit) throw { kind: "other", message: "Missing from the fake: " + JSON.stringify(l) }; return hit.data; } if (name === "load_state" && answers.loads) return answers.loads[(window.turn = (window.turn ?? -1) + 1) % answers.loads.length]; if (window.refuse?.[name]) { const why = refuse[name]; await new Promise((r) => setTimeout(r, window.slow?.[name] ?? 0)); throw why; } if (window.slow?.[name]) { const old = structuredClone(answers[name]); await new Promise((r) => setTimeout(r, slow[name])); return old; } if (name === "music_others") answers.music_state.others = args.on; if (name === "show_place") answers.place_kept.show_place = args.on; if (name in answers) return answers[name]; return null; } }, event: { listen: async (name, f) => { (on[name] ??= []).push(f); return () => {}; } } }; })()`;
export async function look(file, answers, label, w, h, scheme = "dark") {
  let t; for (let i = 0; i < 300 && !t; i++) try { t = await (await fetch(`http://127.0.0.1:${PORT + 1}/json/new?about:blank`, { method: "PUT" })).json(); } catch { await sleep(150); }
  const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise((r) => (ws.onopen = r)); let id = 0, arrived; const wait = new Map(), log = [];
  ws.onmessage = ({ data }) => { const m = JSON.parse(data); if (m.id) { wait.get(m.id)?.(m); } else if (m.method === "Page.loadEventFired") arrived?.(); else if (m.method === "Runtime.exceptionThrown") log.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text); else if (m.method === "Log.entryAdded") log.push(m.params.entry.text + " " + (m.params.entry.url ?? "")); };
  const send = (method, params = {}) => new Promise((r) => { const mine = {}; asked.set(mine, { method, since: Date.now() }); wait.set(++id, (m) => { asked.delete(mine); r(m); }); ws.send(JSON.stringify({ id, method, params })); });
  await send("Runtime.enable"); await send("Log.enable"); await send("Page.enable");
  await send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: false });
  // Windows Server has animations turned off, and a page would follow it. The previews see the same everywhere.
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }, { name: "prefers-reduced-motion", value: "no-preference" }] });
  if (process.env.PREVIEW_SLOW) await send("Emulation.setCPUThrottlingRate", { rate: Number(process.env.PREVIEW_SLOW) });
  await send("Page.addScriptToEvaluateOnNewDocument", { source: mock({ backdrop: { image: wall, stretch: true }, look: { style: style("dockyard"), docked: false }, ...answers }, label) });
  const run = async (e) => { const { result } = await send("Runtime.evaluate", { expression: `(async()=>{${e}})()`, awaitPromise: true, returnByValue: true }); if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails.exception)); return result.result.value; };
  /** Opens an address, or the same page again without one, and waits until it is there and has nothing left to do. A busy computer needs more than `ms`. */
  const go = async (url, ms) => {
    const there = new Promise((r) => (arrived = r)); await send(url ? "Page.navigate" : "Page.reload", url ? { url } : {});
    await Promise.all([Promise.race([there, sleep(15000)]), sleep(ms)]); await run("await new Promise((r) => requestIdleCallback(r, { timeout: 3000 }))");
  };
  await go(`http://127.0.0.1:${PORT}/${file}`, 900);
  /** Turns animations off, as a person can in Windows. */
  const calm = () => send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }, { name: "prefers-reduced-motion", value: "reduce" }] });
  /** A page left open keeps its memory and connections, and a small machine runs out of them after a few dozen. */
  const close = async () => { ws.close(); await fetch(`http://127.0.0.1:${PORT + 1}/json/close/${t.id}`).catch(() => {}); };
  return { log, send, run, go, calm, close,
    async shot(name, clip) { const { result } = await send("Page.captureScreenshot", { format: "png", ...(clip && { clip: { ...clip, scale: clip.scale ?? 1 } }) }); fs.writeFileSync(path.join(OUT, `${name}.png`), Buffer.from(result.data, "base64")); } };
}
export function end() {
  const leave = () => process.exit(process.exitCode ?? 0);
  over = true; edge.once("exit", () => setTimeout(leave, 100)); edge.kill(); server.close(); setTimeout(leave, 3000);
}
