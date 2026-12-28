// Pop-ups and window previews with the bar at the bottom and at the top: which side they stick to and where the best search hit is.
import { look, end, style } from "./preview.mjs";
const top = { look: { style: style("macos"), docked: true, explorer: "columns" } };
let bad = 0;
const ok = (what, right, seen) => { if (!right) bad++; console.log(right ? "ok  " : "BAD ", what, JSON.stringify(seen)); };
const apps = ["Notatnik", "Notion", "Kalendarz"].map((name) => ({ name, target: `C:\\${name}.exe`, used: 0 }));
const song = { id: "a", title: "Przykładowy utwór", artist: "Ktoś", album: "Płyta", source: "aeri", playing: false, position: 61000, duration: 215000, rate: 1, can: { play: true, pause: true, next: true, previous: true, seek: true }, cover: "c1" };
const cover = "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><rect width="9" height="9" fill="#4a7f86"/><circle cx="4.5" cy="4.5" r="3" fill="#e0b36a"/></svg>');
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

  // The gear in the corner lies on nothing and leads to the settings, where the choice of the player lives.
  for (const scheme of ["dark", "light"]) for (const [name, track] of [["playing", song], ["silent", null]]) {
    const M = await look("music.html", { current_popup: "music", music_state: { place: "aeri", others: true, player: false, track }, music_cover: cover, popup_corner: [300, 0], ...extra }, "music", 336, 660, scheme);
    const at = await M.run(`await new Promise((r) => setTimeout(r, 500)); const $ = (s) => document.querySelector(s), place = (n) => n.getBoundingClientRect(), gear = $("#setup"), g = place(gear); ${box}
      const on = [...document.querySelectorAll("#cover, #names, #play, #keys, #line, #windows, header b")].filter((n) => n.offsetWidth).filter((n) => { const p = place(n); return p.left < g.right && g.left < p.right && p.top < g.bottom && g.top < p.bottom; }).map((n) => n.id || n.tagName);
      gear.click(); return { on, names: [gear.title, gear.ariaLabel], corner: [Math.round(b.right - g.right), Math.round(g.top - b.top)], cover: Math.round(place($("#cover")).width), sent: calls.filter(([n]) => n === "widget_settings").map(([, a]) => a.widget).join(), old: document.querySelectorAll("#places, #aeri, #others").length, fits: document.body.scrollHeight <= document.body.clientHeight && b.height < 640 }`);
    ok(`the gear of music, ${name}, ${scheme}, bar at the ${edge}`, !at.on.length && at.names.every((n) => n === "Ustawienia widgetu") && at.corner.every((n) => n > 4 && n < 16) && at.sent === "music" && !at.old && at.fits && (track ? at.cover > 280 : true), at);
    await M.shot(`popups-music-${name}-${scheme}-${edge}`);
    const lost = await M.run(`window.refuse = { music_play: "Nie udało się otworzyć Aeri.", music_open: "Nie udało się otworzyć Aeri." }; document.querySelector("${track ? "#open" : "#play"}").click(); await new Promise((r) => setTimeout(r, 200)); const n = document.querySelector("#change"), shown = n.offsetWidth > 0; ${box} n.click(); return [document.querySelector("#trouble").textContent, shown, calls.filter(([n]) => n === "widget_settings").length, document.body.scrollHeight <= document.body.clientHeight, b.bottom <= innerHeight - 10]`);
    ok(`a player that did not open leads to the choice, ${name}, ${scheme}`, lost.join() === "Nie udało się otworzyć Aeri.,true,2,true,true", lost); if (name === "silent" || edge === "bottom") await M.shot(`popups-music-lost-${name}-${scheme}-${edge}`);
    await M.close();
  }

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

// The assistant's window is closed when unused for long. An unfinished order has to be there on the way back.
const talk = { messages: [], busy: false, shown: true, ask: null, options: { model: "", ask_first: true, trust_basic: true, allow_others: false, account: "" }, ready: true, problem: null, voice: null };
const assistant = (note) => look("assistant.html", { current_popup: "agent", agent_state: talk, agent_accounts: [], agent_connections: [], voice_state: { options: { phrase: "hej", engine: "local" }, installed: false, package: { name: "x", source: "x", download: 1, disk: 1 }, voices: [], live: null, loading: null, problem: null }, left_note: note, popup_corner: [0, 0] }, "agent", 456, 700);
const A = await assistant({ text: "Otwórz notatnik i" });
const draft = await A.run(`await new Promise((r) => setTimeout(r, 300)); const kept = document.querySelector("#text").value; document.querySelector("#text").value = kept + " zapisz"; fire("close"); await new Promise((r) => setTimeout(r, 50));
  fire("agent", { kind: "heard", text: "plik", done: true }); await new Promise((r) => setTimeout(r, 50)); const notes = calls.filter(([n]) => n === "leave_note").map(([, a]) => a.note); return { kept, notes }`);
ok("the assistant keeps an unfinished order, also words that come after closing", draft.kept === "Otwórz notatnik i" && draft.notes[0]?.text === "Otwórz notatnik i zapisz" && draft.notes.at(-1).text.endsWith("zapisz plik"), draft);
// Its settings are in Dockyard Center, and so is the way there when there is nothing to listen with.
const B = await assistant({ text: "" });
const ways = await B.run(`await new Promise((r) => setTimeout(r, 300)); const rest = () => new Promise((r) => setTimeout(r, 60)); const asked = () => calls.filter(([n]) => n === "assistant_settings").map(([, a]) => a?.voice ?? null);
  const seen = []; for (const id of ["tune", "switch", "mic"]) { document.getElementById(id).click(); await rest(); seen.push([id, asked().at(-1), asked().length]); } return { seen, left: document.querySelectorAll("#settings, #back").length }`);
ok("the assistant's buttons open its settings in Dockyard Center", JSON.stringify(ways) === JSON.stringify({ seen: [["tune", null, 1], ["switch", null, 2], ["mic", true, 3]], left: 0 }), ways);
await B.shot("popups-assistant");
console.log(A.log.concat(B.log).filter((l) => !l.includes("favicon")));
if (bad) process.exitCode = 1;
end();
