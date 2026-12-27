// How much memory the pages take in real program windows, off screen. It starts the second ignored test in src/trial.rs with a chosen set of pages.
// node tools/preview/weigh.mjs [dockyard|macos] [pages] [extra browser flags]. Build the tests first. Without a list it takes what the program opens after a start.
import fs from "node:fs"; import os from "node:os"; import path from "node:path"; import { spawn } from "node:child_process";
const ALL = "panel-0,panel-1,bar,bar-1,start,search,launchpad,weather,calendar,quick,music,tray,github,limits,openbot,notices,center-window,picker,assistant,aura,island,touch,preview";
const [style = "macos", pages = ALL, extra = ""] = process.argv.slice(2), PORT = Number(process.env.PREVIEW_PORT ?? 9555), WAIT = Number(process.env.WAIT ?? 12);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms)), room = fs.mkdtempSync(path.join(os.tmpdir(), "dockyard-real-"));
const flags = `--remote-debugging-port=${PORT} --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion ${extra}`;
const program = spawn("cargo", ["test", "--offline", "-q", "-p", "dockyard", "--", "--ignored", "--nocapture", "pages_wait_to_be_weighed"], { env: { ...process.env, TRIAL_ROOM: path.join(room, "ustawienia"), TRIAL_STYLE: style, TRIAL_PAGES: pages, WEBVIEW2_USER_DATA_FOLDER: path.join(room, "browser"), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: flags }, stdio: ["ignore", "pipe", "pipe"] });
let words = ""; program.stderr.on("data", (d) => (words += d)); program.stdout.on("data", (d) => (words += d)); const ended = new Promise((r) => program.on("exit", r));

async function open(url) {
  const ws = new WebSocket(url); await new Promise((r, no) => { ws.onopen = r; ws.onerror = no; }); let id = 0; const wait = new Map(), events = [];
  ws.onmessage = ({ data }) => { const m = JSON.parse(data); if (m.id) wait.get(m.id)?.(m); else events.push(m); };
  return { events, close: () => ws.close(), send: (method, params = {}) => new Promise((r) => { wait.set(++id, r); ws.send(JSON.stringify({ id, method, params })); }) };
}
try {
  let version; for (let i = 0; i < 150 && !version; i++) { try { version = await (await fetch(`http://127.0.0.1:${PORT}/json/version`)).json(); } catch { await sleep(100); } }
  await sleep(WAIT * 1000);
  const B = await open(version.webSocketDebuggerUrl);
  await B.send("Tracing.start", { transferMode: "ReportEvents", traceConfig: { includedCategories: ["disabled-by-default-memory-infra"], excludedCategories: ["*"], memoryDumpConfig: { triggers: [] } } });
  await B.send("Tracing.requestMemoryDump", { levelOfDetail: "detailed" }); await B.send("Tracing.end");
  for (let i = 0; i < 100 && !B.events.some(({ method }) => method === "Tracing.tracingComplete"); i++) await sleep(100);
  const trace = B.events.filter(({ method }) => method === "Tracing.dataCollected").flatMap(({ params }) => params.value);
  const names = Object.fromEntries(trace.filter(({ name }) => name === "process_name").map(({ pid, args }) => [pid, args.name]));
  const mb = (hex) => parseInt(hex, 16) / 2 ** 20, sums = {}; let whole = 0;
  for (const { pid, args } of trace.filter(({ ph }) => ph === "v")) {
    const { process_totals: t, allocators: a } = args.dumps; const box = (sums[pid] ??= { priv: 0, parts: {} });
    if (t?.private_footprint_bytes) { box.priv = mb(t.private_footprint_bytes); if (!names[pid]?.includes("tracing")) whole += box.priv; }
    for (const [name, { attrs = {} }] of Object.entries(a ?? {})) { const size = attrs.effective_size ?? attrs.size; if (size && !name.startsWith("global/")) (box.parts[name] = Math.max(box.parts[name] ?? 0, mb(size.value))); }
  }
  console.log(`== ${style} | ${pages === ALL ? "everything" : pages} | ${extra || "-"}: browser ${whole.toFixed(0)} MB`);
  for (const [pid, { priv, parts }] of Object.entries(sums)) {
    const top = Object.entries(parts).filter(([name]) => !name.includes("/")).sort((x, y) => y[1] - x[1]).slice(0, 7).map(([name, size]) => `${name} ${size.toFixed(1)}`);
    if (priv > 4) console.log(`  ${names[pid] ?? pid} ${priv.toFixed(0)} MB: ${top.join(", ")}`);
    if (process.env.DEEP && priv > 4) console.log("     " + Object.entries(parts).filter(([name, size]) => size > 1 && name.includes("/")).sort((x, y) => y[1] - x[1]).slice(0, Number(process.env.DEEP)).map(([name, size]) => `${name} ${size.toFixed(1)}`).join("\n     "));
  }
  if (process.env.TIMES) for (const page of await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()) {
    const P = await open(page.webSocketDebuggerUrl), name = new URL(page.url).pathname.slice(1, -5), from = Number(words.match(new RegExp(`start ${name}(?:-0)? (\\d+)`))?.[1]);
    const { result } = await P.send("Runtime.evaluate", { returnByValue: true, expression: `(() => { const n = performance.getEntriesByType("navigation")[0], paint = performance.getEntriesByName("first-contentful-paint")[0]; return [performance.timeOrigin, n.domContentLoadedEventEnd, paint?.startTime ?? 0, document.querySelectorAll("*").length, document.visibilityState] })()` });
    const [origin, ready, paint, nodes, seen] = result.result.value; console.log(`  time ${name}: page starts after ${(origin - from).toFixed(0)} ms, ready ${(origin - from + ready).toFixed(0)}, first picture ${paint ? (origin - from + paint).toFixed(0) : "-"}; ${nodes} elements, ${seen}`); P.close();
  }
  B.close();
} catch (error) { console.log("BAD ", error.message ?? error, words.slice(-1500)); process.exitCode = 1; }
finally {
  try { const page = (await (await fetch(`http://127.0.0.1:${PORT}/json`)).json())[0], P = await open(page.webSocketDebuggerUrl); P.send("Runtime.evaluate", { expression: `window.__TAURI__.core.invoke("trial_end")` }); await Promise.race([ended, sleep(3000)]); } catch {}
  program.kill(); await sleep(300); for (let i = 0; i < 10; i++) try { fs.rmSync(room, { recursive: true, force: true }); break; } catch { await sleep(300); }
  process.exit();
}
