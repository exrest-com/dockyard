// How much processor the bar takes with each living background, in a real program window off the screen. It starts the same ignored test as weigh.mjs.
// node tools/preview/cost.mjs [island|macos]. Build the tests first. All processes of the browser count, also the one that draws. Close to a minute.
import fs from "node:fs"; import os from "node:os"; import path from "node:path"; import { spawn } from "node:child_process";
// It does not load preview.mjs, because that one starts a browser of its own, which would take the processor too.
const base = process.argv[2] ?? "island", PORT = Number(process.env.PREVIEW_PORT ?? 9555), SPAN = Number(process.env.SPAN ?? 6);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms)), room = fs.mkdtempSync(path.join(os.tmpdir(), "dockyard-real-"));
const program = spawn("cargo", ["test", "--offline", "-q", "-p", "dockyard", "--", "--ignored", "--nocapture", "pages_wait_to_be_weighed"], { env: { ...process.env, TRIAL_ROOM: path.join(room, "ustawienia"), TRIAL_STYLE: base, TRIAL_PAGES: "panel-0", WEBVIEW2_USER_DATA_FOLDER: path.join(room, "browser"), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT} --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion` } });
let words = ""; program.stderr.on("data", (d) => (words += d)); program.stdout.on("data", (d) => (words += d)); const ended = new Promise((r) => program.on("exit", r));
async function open(url) {
  const ws = new WebSocket(url); await new Promise((r, no) => { ws.onopen = r; ws.onerror = no; }); let id = 0; const wait = new Map();
  ws.onmessage = ({ data }) => { const m = JSON.parse(data); if (m.id) wait.get(m.id)?.(m); };
  return { send: (method, params = {}) => new Promise((r) => { wait.set(++id, (m) => r(m.result ?? m)); ws.send(JSON.stringify({ id, method, params })); }) };
}
const usual = JSON.parse(fs.readFileSync(new URL(`../../styles/${base}.json`, import.meta.url), "utf8")), parts = Object.fromEntries("title,weather,music,start,search,assistant,apps,tray,status,clock,shelf,bar,meters,notices".split(",").map((name) => [name, true]));
const track = (playing) => ({ id: "t", title: "Nocny kurs", artist: "Zespół", album: "Miasto", cover: null, playing, position: 6e4, duration: 2e5, rate: playing ? 1 : 0, player: "Aeri", can: { play: true, pause: true, next: true, previous: true, seek: true } });
const answers = (life, playing) => ({
  panel_ready: { groups: [], shown: true, covered: false, parts, status: { volume: 60, muted: false, network: "wired", battery: null, charging: false } },
  weather: { place: { name: "P" }, options: { unit: "celsius", beside: "nothing" }, data: { current: { temperature_2m: -3, apparent_temperature: -8, weather_code: 73, is_day: 1 }, daily: { temperature_2m_min: [-6], temperature_2m_max: [-1], precipitation_probability_max: [70] } } },
  music_state: { starting: false, track: track(playing) }, music_cover: null, github_news: { on: false }, limits_state: null, openbot_state: null, notices_sign: { fresh: 0, total: 0, number: false }, calendars_state: null, calendar_events: [], agent_state: { problem: null }, load_state: null,
  look: { style: { ...usual, life, widths: { ...usual.widths, music: 330 } }, docked: true, explorer: "tiles" }, pill_seed: null, pill_shape: null,
});
try {
  let version; for (let i = 0; i < 300 && !version; i++) { try { version = await (await fetch(`http://127.0.0.1:${PORT}/json/version`)).json(); } catch { await sleep(100); } }
  const B = await open(version.webSocketDebuggerUrl); let page; let list = []; for (let i = 0; i < 80 && !page; i++) { list = await (await fetch(`http://127.0.0.1:${PORT}/json`)).json(); page = list.find(({ url }) => url.includes("panel.html")); await sleep(100); } if (!page) throw new Error(`no page among ${JSON.stringify(list.map(({ url, type }) => [type, url]))}`);
  const P = await open(page.webSocketDebuggerUrl); await P.send("Page.enable");
  const spent = async () => Object.fromEntries((await B.send("SystemInfo.getProcessInfo")).processInfo.map(({ id, type, cpuTime }) => [id, { type, cpuTime }]));
  let script; const rounds = base === "island" ? [["none", true], ["wave", true], ["wave", false], ["aurora", false], ["light", false], ["weather", false], ["none", false]] : [["none", true], ["none", false]];
  for (const [life, playing] of rounds) {
    if (script) await P.send("Page.removeScriptToEvaluateOnNewDocument", { identifier: script });
    script = (await P.send("Page.addScriptToEvaluateOnNewDocument", { source: `{ const said = ${JSON.stringify(answers(life, playing))}, { core } = window.__TAURI__; window.__TAURI__.core = { ...core, invoke: (name, args) => (name in said ? Promise.resolve(structuredClone(said[name])) : core.invoke(name, args)) }; }` })).identifier;
    await P.send("Page.reload"); await sleep(2200);
    const seen = (await P.send("Runtime.evaluate", { returnByValue: true, expression: `(() => { const c = document.querySelector("#life"), p = document.querySelector("#pill"); return [document.documentElement.dataset.life ?? "-", c.checkVisibility(), document.visibilityState, p.dataset.mode ?? "bar", p.offsetWidth].join(" "); })()` })).result.value;
    const from = await spent(), start = performance.now(); await sleep(SPAN * 1000); const to = await spent(), time = (performance.now() - start) / 1000, sum = {};
    for (const [id, { type, cpuTime }] of Object.entries(to)) sum[type] = (sum[type] ?? 0) + (cpuTime - (from[id]?.cpuTime ?? 0)) / time * 100;
    console.log(`${base} ${life}${playing ? ", music playing" : ""}: ${Object.values(sum).reduce((a, b) => a + b, 0).toFixed(1)}% of a core (${Object.entries(sum).filter(([, v]) => v > 0.05).map(([k, v]) => `${k} ${v.toFixed(1)}`).join(", ")}) | ${seen}`);
  }
  P.send("Runtime.evaluate", { expression: `window.__TAURI__.core.invoke("trial_end")` });
} catch (error) { console.log("BAD ", error.message ?? error, words.slice(-1500)); process.exitCode = 1; }
finally {
  await Promise.race([ended, sleep(3000)]); program.kill(); await sleep(300); for (let i = 0; i < 10; i++) try { fs.rmSync(room, { recursive: true, force: true }); break; } catch { await sleep(300); }
  process.exit();
}
