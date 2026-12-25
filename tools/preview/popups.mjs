// Pop-ups and window previews with the bar at the bottom and at the top: which side they stick to and where the best search hit is.
import { look, end, style } from "./preview.mjs";
const top = { look: { style: style("macos"), docked: true } };
let bad = 0;
const ok = (what, right, seen) => { if (!right) bad++; console.log(right ? "ok  " : "BAD ", what, JSON.stringify(seen)); };
const apps = ["Notatnik", "Notion", "Kalendarz"].map((name) => ({ name, target: `C:\\${name}.exe`, used: 0 }));
const box = `const b = document.body.getBoundingClientRect();`;

for (const [edge, extra] of [["bottom", {}], ["top", top]]) {
  const S = await look("search.html", { current_popup: "search", list_apps: apps, agent_state: {}, center_state: {}, find_files: [], popup_corner: [1000, 0], ...extra }, "search", 676, 640);
  const seen = await S.run(`const n = document.querySelector("#search"); n.value = "not"; n.dispatchEvent(new Event("input")); await new Promise((r) => setTimeout(r, 500));
    const field = document.querySelector("#field").getBoundingClientRect(), all = [...document.querySelectorAll(".entry")], best = document.querySelector(".current"), list = document.querySelector("#results").getBoundingClientRect();
    return { field: Math.round(field.top), list: Math.round(list.top), best: best.textContent, height: best.offsetHeight, others: [...new Set(all.filter((x) => x !== best).map((x) => x.offsetHeight))], first: all[0] === best, last: all.at(-1) === best, x: getComputedStyle(document.body).getPropertyValue("--at-x") }`);
  ok(`search, bar at the ${edge}`, (edge === "top" ? seen.field < seen.list && seen.first : seen.field > seen.list && seen.last) && seen.height === 60 && seen.others.join() === "42" && seen.x === "-1008px" && /^N?Not/.test(seen.best), seen);
  await S.shot(`popups-search-${edge}`);

  const Q = await look("music.html", { current_popup: "music", music_state: { place: "aeri", others: true, track: null }, popup_corner: [300, 0], ...extra }, "music", 336, 660);
  const card = await Q.run(`await new Promise((r) => setTimeout(r, 400)); ${box} return { top: Math.round(b.top), below: Math.round(innerHeight - b.bottom), height: Math.round(b.height), origin: getComputedStyle(document.body).transformOrigin.split(" ")[1] }`);
  ok(`music card, bar at the ${edge}`, card.height < 640 && (edge === "top" ? card.top === 10 && card.origin === "0px" : card.below === 10 && card.origin !== "0px"), card);

  // Hidden icons: a low card in a tall window, so it has to stick to the bar and not float.
  const dot = "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20"><circle cx="10" cy="10" r="8" fill="#6cf"/></svg>');
  const icons = Array.from({ length: 6 }, (_, i) => ({ id: `i${i}`, tip: `Program ${i}`, image: dot }));
  const T = await look("tray.html", { current_popup: "tray", tray_icons: icons, center_state: { meters: true }, popup_corner: [1000, 0], ...extra }, "tray", 400, 460);
  const hidden = await T.run(`await new Promise((r) => setTimeout(r, 400)); ${box} return { top: Math.round(b.top), below: Math.round(innerHeight - b.bottom), height: Math.round(b.height), icons: document.querySelectorAll("#icons button").length, fit: calls.filter(([n]) => n === "quick_fit").at(-1)[1].height }`);
  ok(`hidden icons, bar at the ${edge}`, hidden.icons === 6 && hidden.height < 200 && hidden.fit === hidden.height && (edge === "top" ? hidden.top : hidden.below) === 10, hidden);
  await T.shot(`popups-tray-${edge}`);

  const V = await look("preview.html", { place_preview: null, ...extra }, "preview", 1200, 440);
  const windows = [1, 2].map((id) => ({ id, title: `Okno ${id}`, active: id === 1, width: 1600, height: 900 }));
  const panel = await V.run(`fire("open", ${JSON.stringify({ seq: 1, fresh: true, target: "a", name: "Notatnik", windows, center: 600, top: edge === "top" ? 32 : 952, width: 1200, height: 440, below: edge === "top" })}); await new Promise((r) => setTimeout(r, 300));
    const p = document.querySelector("#panel").getBoundingClientRect(); return { top: Math.round(p.top), below: Math.round(innerHeight - p.bottom), sent: calls.filter(([n]) => n === "place_preview").at(-1)[1].placement.shift, y: document.querySelector("#panel").style.getPropertyValue("--at-y") }`);
  ok(`window previews, bar at the ${edge}`, edge === "top" ? panel.top === 8 && panel.sent[1] < 0 && panel.y === "-40px" : panel.below === 8 && panel.sent[1] > 0, panel);
  await V.shot(`popups-preview-${edge}`);
  console.log(S.log.concat(Q.log, T.log, V.log).filter((l) => !l.includes("favicon")));
}
if (bad) process.exitCode = 1;
end();
