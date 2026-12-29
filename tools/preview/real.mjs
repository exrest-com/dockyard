// The Files window and Launchpad in real program windows with the real disk, off screen. Unlike the other previews, the answers come from Rust.
// It starts the ignored test in src/trial.rs, works only on files it makes in its own temporary folder, and leaves the clipboard alone.
// Run it from the main project folder: node tools/preview/real.mjs [dockyard|macos]. Build the tests first, or the time limit runs out.
import fs from "node:fs"; import os from "node:os"; import path from "node:path"; import { spawn } from "node:child_process";
const style = process.argv[2] ?? "dockyard", PORT = Number(process.env.PREVIEW_PORT ?? 9555), OUT = path.resolve(".preview");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const room = fs.mkdtempSync(path.join(os.tmpdir(), "dockyard-real-")), disk = path.join(room, "Próba");
fs.mkdirSync(OUT, { recursive: true }); fs.mkdirSync(path.join(disk, "Cel"), { recursive: true });
fs.writeFileSync(path.join(disk, "notatka.txt"), "zażółć gęślą jaźń\n"); fs.copyFileSync("icons/launchpad.png", path.join(disk, "obrazek.png")); fs.writeFileSync(path.join(room, "z zewnątrz.txt"), "dropped");
const program = spawn("cargo", ["test", "--offline", "-q", "-p", "dockyard", "--", "--ignored", "--nocapture", "pages_work_in_real_windows"], { env: { ...process.env, TRIAL_PORT: PORT, TRIAL_ROOM: path.join(room, "settings"), TRIAL_STYLE: style }, stdio: ["ignore", "inherit", "inherit"] });
const ended = new Promise((r) => program.on("exit", r));
let bad = 0; const check = (name, fine, more = "") => { if (!fine) bad++; console.log(fine ? "ok  " : "BAD ", name, more && JSON.stringify(more)); };

async function attach(file) {
  let page; for (let i = 0; i < 150 && !page; i++) { try { page = (await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()).find(({ url }) => url.endsWith(file)); } catch {} if (!page) await sleep(200); }
  if (!page) throw new Error("no window with " + file);
  const ws = new WebSocket(page.webSocketDebuggerUrl); await new Promise((r) => (ws.onopen = r)); let id = 0; const wait = new Map(), log = [];
  ws.onmessage = ({ data }) => { const m = JSON.parse(data); if (m.id) wait.get(m.id)?.(m); else if (m.method === "Runtime.exceptionThrown") log.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.exception?.value ?? m.params.exceptionDetails.text); else if (m.method === "Log.entryAdded") log.push(m.params.entry.text + " " + (m.params.entry.url ?? "")); };
  const send = (method, params = {}) => new Promise((r) => { wait.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  await send("Runtime.enable"); await send("Log.enable"); await send("Page.enable");
  // The window is on the list before its page has started. A reload at that moment would give a page without an address of its own.
  for (let i = 0; i < 100 && (await send("Runtime.evaluate", { expression: `location.pathname.endsWith("${file}") && document.readyState === "complete"` })).result?.result?.value !== true; i++) await sleep(100);
  await send("Page.reload"); await sleep(2500);
  return { log, send, async run(e) { const { result } = await send("Runtime.evaluate", { expression: `(async()=>{const invoke = window.__TAURI__.core.invoke; ${e}})()`, awaitPromise: true, returnByValue: true }); if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails.exception)); return result.result.value; },
    async until(e, ms = 4000) { for (const end = Date.now() + ms; Date.now() < end; await sleep(100)) if (await this.run(`return Boolean(${e})`)) return true; return false; },
    async shot(name) { const { result } = await send("Page.captureScreenshot", { format: "png" }); fs.writeFileSync(path.join(OUT, `${name}.png`), Buffer.from(result.data, "base64")); } };
}

try {
  const F = await attach("files.html"); const text = (words) => `document.body.innerText.includes(${JSON.stringify(words)})`;
  const act = (what) => F.run(`return await invoke("files_act", { act: ${JSON.stringify(what)} }).catch((e) => ({ error: String(e) }))`);
  check("the sidebar has real places", await F.until(`${text("Pobrane")} && ${text("Kosz")}`));
  await F.run(`await invoke("trial_go", ${JSON.stringify({ path: disk, select: path.join(disk, "obrazek.png") })})`);
  check("it opens a folder from outside", await F.until(`${text("notatka")} && ${text("Cel")}`));
  check("the picture has a thumbnail", await F.until(`[...document.images].some((img) => img.src.startsWith("data:") && img.naturalWidth > 60)`, 8000));
  await sleep(500); await F.shot(`real-files-${style}`);
  fs.writeFileSync(path.join(disk, "nowy z dysku.txt"), "x");
  check("a change on the disk shows by itself", await F.until(text("nowy z dysku")));
  const named = await act({ what: "rename", path: path.join(disk, "notatka.txt"), name: "lista.txt" });
  check("renaming", fs.existsSync(path.join(disk, "lista.txt")) && await F.until(text("lista")), named);
  const gone = await act({ what: "delete", paths: [path.join(disk, "lista.txt")] });
  check("deleting to the Recycle Bin", !fs.existsSync(path.join(disk, "lista.txt")) && await F.until(`!${text("lista")}`), gone);
  const back = await act({ what: "undo" });
  check("undo brings the file back", fs.readFileSync(path.join(disk, "lista.txt"), "utf8").startsWith("zażółć"), back);
  const box = await F.run(`const all = [...document.querySelectorAll("*")].filter((n) => !n.children.length && n.textContent.trim() === "nowy z dysku.txt" || n.textContent.trim() === "nowy z dysku"); const r = all.at(-1).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]`);
  const data = { items: [], files: [path.join(room, "z zewnątrz.txt")], dragOperationsMask: 1 };
  for (const type of ["dragEnter", "dragOver", "dragOver", "drop"]) { await F.send("Input.dispatchDragEvent", { type, x: box[0], y: box[1], data }); await sleep(150); }
  let landed = false; for (let i = 0; i < 40 && !landed; i++) { landed = fs.existsSync(path.join(disk, "z zewnątrz.txt")); await sleep(100); }
  check("a file dropped from outside moves here, as in Windows on one drive", landed && !fs.existsSync(path.join(room, "z zewnątrz.txt")));
  await F.shot(`real-files-after-${style}`);
  // The wallpaper behind the glass has to follow while the window moves, not after it. The screen is far away, so only the message is timed here.
  const trip = await F.run(`const heard = []; const stop = await window.__TAURI__.event.listen("own-spot", ({ payload }) => heard.push([payload.x, performance.timeOrigin + performance.now()]));
    const scale = devicePixelRatio, start = (await invoke("own_spot")).x, went = new Map(await invoke("trial_slide", { steps: 120 })); await new Promise((r) => setTimeout(r, 300)); stop();
    const late = heard.map(([x, at]) => at - went.get(Math.round((x - start) * scale))).filter((ms) => !Number.isNaN(ms)).sort((a, b) => a - b); return { heard: late.length, middle: Math.round(late[late.length >> 1] * 10) / 10, last: Math.round(late.at(-1) * 10) / 10 }`);
  check("a moving window tells its page where it is, at once", trip.heard > 80 && trip.middle < 8, trip); console.log("     ", JSON.stringify(trip));
  check("the page has no errors", !F.log.filter((line) => !line.includes("favicon")).length, F.log);

  const L = await attach("launchpad.html");
  check("Launchpad shows installed programs", await L.until(`document.images.length > 20`, 8000), await L.run(`return document.images.length`));
  check("and their icons load", await L.until(`[...document.images].filter((img) => img.naturalWidth >= 58).length > 60`, 9000), await L.run(`return [...document.images].filter((img) => img.naturalWidth >= 58).length`));
  await L.shot(`real-launchpad-${style}`);
  check("the page has no errors", !L.log.filter((line) => !line.includes("favicon")).length, L.log);
  await L.run(`setTimeout(() => invoke("trial_end"), 50)`);
} catch (e) { bad++; console.log("BAD ", e.message); program.kill(); }
await Promise.race([ended, sleep(4000)]); program.kill(); await sleep(300);
for (let i = 0; i < 20; i++) try { fs.rmSync(room, { recursive: true, force: true }); break; } catch { await sleep(300); } // the browser lets go of its folder a moment after the program ends
console.log(bad ? `${bad} bad` : "all fine"); process.exit(bad ? 1 : 0);
