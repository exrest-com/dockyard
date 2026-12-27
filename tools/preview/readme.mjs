// Images for the README: the header and Dockyard Center in both themes. Run it after changing the look; it writes to docs/images.
// The header is drawn to look like the bar, in English and in Polish. Dockyard Center is the real page with a fake program. The tile icons lie next to them as SVG. Both are made in English and in Polish.
import fs from "node:fs"; import { look, end } from "./preview.mjs"; import { answers, all, centre } from "./computer.mjs";
const OUT = "docs/images"; fs.mkdirSync(OUT, { recursive: true });
/** A screenshot at double density, with transparent corners. WebP, because it is several times lighter than PNG. */
async function save(page, name, clip) {
  await page.send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
  const { result } = await page.send("Page.captureScreenshot", { format: "webp", quality: 92, clip: { ...clip, scale: 1 } });
  fs.writeFileSync(`${OUT}/${name}.webp`, Buffer.from(result.data, "base64"));
}
const size = (page, width, height) => page.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 2, mobile: false });

/* ---- header ---- */
const [W, H] = [1080, 400];
const head = await look("theme.css", answers(all), "center", W, H); await size(head, W, H);
const css = `
 :root { color-scheme: normal !important; } html { background: linear-gradient(transparent, transparent) !important; } html, body { margin: 0; height: 100%; }
 body { position: relative; overflow: hidden; clip-path: inset(0 round 26px); background: transparent; color: #fff; font-family: "Segoe UI Variable Text", "Segoe UI", sans-serif; }
 body::before { content: ""; position: absolute; inset: 0; background: linear-gradient(100deg, #0d0e11, #15171c); } .isl { white-space: nowrap; flex: none; } .light { position: absolute; right: -120px; top: -60px; width: 900px; height: 620px; background: radial-gradient(closest-side, rgb(120 150 190 / 20%), transparent); }
 h1 { position: absolute; left: 58px; top: 78px; margin: 0; font: 600 92px/1 "Segoe UI Variable Display", "Segoe UI", sans-serif; letter-spacing: -.035em; }
 p { position: absolute; left: 63px; top: 190px; margin: 0; font-size: 25px; color: rgb(255 255 255 / 66%); }
 .box { position: absolute; bottom: 75px; width: 78px; border-radius: 20px; box-shadow: inset 0 1.5px 0 rgb(255 255 255 / 38%), inset 0 0 0 1px rgb(255 255 255 / 10%), 0 18px 44px rgb(0 0 0 / 34%); }
 .box::after { content: ""; position: absolute; inset: 0; border-radius: inherit; background: linear-gradient(rgb(255 255 255 / 16%), transparent 42%, rgb(0 0 0 / 16%)); }
 .bar { position: absolute; left: 18px; right: 18px; bottom: 18px; display: grid; grid-template-columns: 1fr auto 1fr; gap: 10px; font-size: 14px; }
 .bar > div { display: flex; gap: 8px; } .bar > div:last-child { justify-content: flex-end; }
 .isl { display: flex; align-items: center; gap: 10px; height: 50px; padding: 0 14px; border-radius: 15px; background: #1b1c20; box-shadow: inset 0 0 0 1px rgb(255 255 255 / 11%); }
 .isl svg { width: 22px; height: 22px; fill: none; stroke: currentColor; stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round; }
 .isl b { font-weight: 600; } .isl small { display: block; font-size: 12px; color: rgb(255 255 255 / 60%); } .isl span > b { display: block; line-height: 17px; }
 #sky { width: 30px; height: 30px; display: grid; place-items: center; } #sky svg { width: 30px; height: 30px; stroke: none; }
 #hub svg { fill: currentColor; stroke: none; } .cov { width: 34px; height: 34px; border-radius: 9px; background: linear-gradient(135deg, #5fb3a3, #38a8ff 55%, #a46cf5); }
 .mid { gap: 18px !important; padding: 0 18px; } .win { fill: #4fb0fe !important; stroke: none !important; } .app { width: 26px; height: 26px; border-radius: 8px; }
 .ring { transform: rotate(-90deg); stroke-width: 1.7 !important; } .ring circle { stroke: rgb(255 255 255 / 13%); } .ring circle + circle { stroke: #4fb0fe; stroke-dasharray: var(--p) 100; }
 #orb { display: grid; place-items: center; width: 28px; height: 28px; --size: 28px; } #orb > * { width: 28px; height: 28px; } .meter { display: flex; align-items: center; gap: 7px; font-size: 12px; color: rgb(255 255 255 / 70%); } .meter + .meter { margin-left: -2px; } .meter i { position: relative; display: grid; place-items: center; width: 32px; height: 32px; } .meter i svg { position: absolute; inset: 0; width: 32px; height: 32px; } .meter i b { font-style: normal; font-weight: 600; font-size: 11.5px; color: #fff; }`;
await head.run(`document.head.innerHTML = '<meta charset="utf-8"><link rel="stylesheet" href="/theme.css"><link rel="stylesheet" href="/agent.css"><link rel="stylesheet" href="/sky.css"><style>' + ${JSON.stringify(css)} + '</style>';
 document.body.className = ""; document.body.innerHTML = ${JSON.stringify(`
 <i class="light"></i>
 <h1>Dockyard</h1><p id="motto"></p>
 <i class="box" style="right:206px;height:158px;background:#f2b84b"></i><i class="box" style="right:114px;height:236px;background:#5fb3a3"></i><i class="box" style="right:22px;height:118px;background:#e8705a"></i>
 <div class="bar">
  <div><div class="isl"><span id="sky"></span><b>3°</b></div><div class="isl"><i class="cov"></i><span><b id="song"></b><small id="band"></small></span></div><div class="isl"><span id="hub"></span><b id="fresh"></b></div></div>
  <div><div class="isl mid"><svg class="win" viewBox="0 0 20 20"><rect x="3" y="3" width="6" height="6" rx="1.6"/><rect x="11" y="3" width="6" height="6" rx="1.6"/><rect x="3" y="11" width="6" height="6" rx="1.6"/><rect x="11" y="11" width="6" height="6" rx="1.6"/></svg><svg viewBox="0 0 20 20"><circle cx="8.8" cy="8.8" r="5.3"/><path d="m12.8 12.8 4 4"/></svg><span id="orb"></span><i class="app" style="background:#4a8fe0"></i><i class="app" style="background:#8a6cf0"></i><i class="app" style="background:#3f4148"></i></div></div>
  <div><div class="isl">${[16, 58, 53].map((p) => `<span class="meter"><i><svg class="ring" viewBox="0 0 20 20" style="--p:${p}"><circle cx="10" cy="10" r="8.6"/><circle cx="10" cy="10" r="8.6" pathLength="100"/></svg><b>${p}</b></i></span>`).join("")}</div><div class="isl"><svg viewBox="0 0 20 20"><path d="M2.8 8.2a10.4 10.4 0 0 1 14.4 0M5.4 11a6.6 6.6 0 0 1 9.2 0"/><circle cx="10" cy="14.4" r="1.2" fill="currentColor" stroke="none"/></svg><svg viewBox="0 0 20 20"><path d="M3 8v4h2.8L9.5 15V5L5.8 8ZM12.2 7.8a3.2 3.2 0 0 1 0 4.4"/></svg><b>19:27</b></div></div>
 </div>`)};
 const [sky, agent, changes] = await Promise.all([import("/sky.js"), import("/agent.js"), import("/changes.js")]);
 document.querySelector("#sky").innerHTML = sky.describe(2, 1).icon; document.querySelector("#hub").innerHTML = changes.GITHUB; document.querySelector("#orb").append(agent.orb());
 await new Promise((r) => setTimeout(r, 500));`);
for (const [name, words] of [
  ["header", { motto: "Your own taskbar for Windows 11", song: "Night Drive", band: "The Band", fresh: "2 new" }],
  ["header-pl", { motto: "Własny pasek dla Windows 11", song: "Nocny kurs", band: "Zespół", fresh: "2 nowe" }],
]) {
  await head.run(`for (const [id, text] of Object.entries(${JSON.stringify(words)})) document.getElementById(id).textContent = text;`);
  await save(head, name, { x: 0, y: 0, width: W, height: H });
}

/* ---- Dockyard Center ---- */
const wall = "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="960" height="540"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#1d3b46"/><stop offset=".55" stop-color="#3f7f7a"/><stop offset="1" stop-color="#e0a95a"/></linearGradient></defs><rect width="960" height="540" fill="url(#g)"/></svg>');
const more = (lang) => ({ backdrop: { image: wall, stretch: true }, github_news: { on: true, ready: true, latest: { repo: "exrest-com/dockyard" } }, music_state: { ...answers(all).music_state, track: lang === "pl" ? { title: "Nocny kurs", artist: "Zespół" } : { title: "Night Drive", artist: "The Band" } } });
const logs = [...head.log];
for (const [scheme, name, solid, lang] of [["dark", "center-dark", "#17181b", "en"], ["light", "center-light", "#f6f6f7", "en"], ["dark", "center-dark-pl", "#17181b", "pl"], ["light", "center-light-pl", "#f6f6f7", "pl"]]) {
  process.env.PREVIEW_LANG = lang;
  const page = await centre(undefined, { scheme, more: more(lang) }); await size(page, 1180, 540);
  // The background on `html` keeps the window background inside; without it, it would spill over the whole page and leave a square frame.
  const box = await page.run(`const s = document.createElement("style"); s.textContent = ":root { color-scheme: normal !important; } html { background: linear-gradient(transparent, transparent) !important; } body.glass { background: ${solid} !important; box-shadow: none !important; border-radius: 14px; overflow: hidden; }"; document.head.append(s);
    document.querySelector("#time").textContent = "19:27";
    const tints = ["#4a8fe0", "#f2b84b", "#5fb3a3", "#e8705a", "#8a6cf0"]; document.querySelectorAll("#stage :is(.shelf, .apps) img").forEach((n, i) => (n.src = decodeURIComponent(n.src).replace(/fill="#[0-9a-f]+"/, 'fill="' + tints[i % 5] + '"').replaceAll("#", "%23")));
    await new Promise((r) => setTimeout(r, 600)); const { x, y, width, height } = document.body.getBoundingClientRect(); return { x, y, width, height };`);
  await save(page, name, box); logs.push(...page.log);
}
console.log(logs.filter((l) => !l.includes("favicon"))); end();
