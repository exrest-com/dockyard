// The Island style: the pill at the top and what grows out of it. `node tools/preview/island.mjs [pill|copy|popups|notes|life|center|rest]` checks only one part, and `rest` is copy, notes and center.
import { look, style, sleep, end } from "./preview.mjs"; import { agentOf, all, botOf, calendarOf, centre, limitsOf, styles, usageOf } from "./computer.mjs";
const ok = (name, good, extra = "") => console.log(good ? "ok  " : "BAD ", name, extra);
const logs = [], only = process.argv[2], part = (name) => !only || only === name || (only === "rest" && ["copy", "notes", "center"].includes(name));
const icon = (c) => "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="${c}"/><circle cx="16" cy="16" r="7" fill="#fff" fill-opacity=".8"/></svg>`);
const COVER = "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><defs><linearGradient id="a" x2="1" y2="1"><stop stop-color="#f2a65a"/><stop offset="1" stop-color="#5b3f8c"/></linearGradient></defs><rect width="64" height="64" fill="url(#a)"/><circle cx="42" cy="24" r="9" fill="#ffe2b0"/></svg>');
const island = (change = {}) => ({ ...style("island"), ...change, bar: { ...style("island").bar, ...change.bar } });
const track = { id: "t", title: "Nocny kurs", artist: "Zespół", album: "Miasto", cover: "c", playing: true, position: 60_000, duration: 200_000, rate: 0, player: "Aeri", can: { play: true, pause: true, next: true, previous: true, seek: true } };
const forecast = (code = 73, day = 1) => ({ place: { name: "Przykładowo" }, show_place: true, options: { unit: "celsius", beside: "nothing", details: true, hours: true, days: true }, data: { current: { temperature_2m: -3.4, apparent_temperature: -8, weather_code: code, is_day: day }, daily: { temperature_2m_min: [-6], temperature_2m_max: [-1], precipitation_probability_max: [70] } } });
const usage = (session, week) => usageOf({ used: session, resets: Date.now() / 1000 + 7500 }, { used: week, resets: Date.now() / 1000 + 4 * 86400 });
const people = { ...botOf({ server: true, version: null }), agents: ["Ada", "Listonosz", "Kuba"].map((name) => agentOf(name)) };
const answers = (more = {}) => ({
  panel_ready: { groups: [], shown: true, covered: more.covered ?? false, parts: { ...all, limits: true, openbot: true, ...more.parts }, status: { volume: 60, muted: false, network: "wired", battery: null, charging: false } },
  weather: forecast(more.code, more.day), music_state: { starting: false, track: more.track === undefined ? track : more.track }, music_cover: COVER, music_volume: { player: "a", level: 40, muted: false },
  github_news: { on: true, ready: true, trouble: null, unread: 3, arrived: [], latest: null }, limits_state: limitsOf([{ id: "claude", who: "ania@example.com", usage: usage(41, 9) }, { id: "codex", who: "ania@example.com", usage: usage(12, 30) }], { detail: "rings" }),
  openbot_state: people, openbot_faces: {}, notices_sign: { fresh: 2, total: 5, number: false }, calendars_state: null, calendar_events: [], icon: icon("#4a8fe0"), agent_state: { problem: null },
  load_state: { cpu: 16, memory: { used: 18 * 2 ** 30, total: 32 * 2 ** 30 }, disks: [{ letter: "C", used: 5e11, total: 1e12 }], cpu_heat: 48, gpu: { name: "Karta", heat: 53 } },
  look: { style: more.style ?? island(), docked: true, explorer: "tiles" }, pill_seed: null, ...more.answers,
});
const HERE = `http://127.0.0.1:${process.env.PREVIEW_PORT ?? 9555}`;
/** A page as it stands in the middle of a 2560 px wide screen, with the wallpaper around it. */
async function open(file, label, width, height, more = {}, scheme = "dark") {
  const page = await look("theme.css", answers(more), label, width, height, scheme);
  await page.send("Emulation.setDeviceMetricsOverride", { width, height, screenWidth: 2560, screenHeight: 1440, deviceScaleFactor: 1, mobile: false });
  await page.go(`${HERE}/${file}`, 900);
  await page.run(`const back = document.createElement("style"); back.textContent = 'html { background: linear-gradient(120deg, #33304e, #6d5b6d 45%, #b08d7f) !important; }'; document.head.append(back);`);
  return page;
}
const box = `const box = (n) => { const b = (typeof n === "string" ? document.querySelector(n) : n).getBoundingClientRect(); return { left: b.left, top: b.top, right: b.right, bottom: b.bottom, width: b.width, height: b.height }; };`;
/** What is really visible in the pill, from the left. */
const seen = `${box} const pill = box("#pill"), list = [...document.querySelectorAll("[data-piece]")].filter((n) => { const b = box(n); return b.width && n.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && !n.closest("#spare"); }).map((n) => ({ name: n.dataset.piece, ...box(n) })).sort((a, b) => a.left - b.left);
  const trouble = []; list.forEach((one, i) => { if (one.left < pill.left - .6 || one.right > pill.right + .6 || one.top < pill.top - .6 || one.bottom > pill.bottom + .6) trouble.push(one.name + " sticks out by " + [pill.left - one.left, one.right - pill.right].map(Math.round)); if (list[i + 1] && one.right > list[i + 1].left + .6) trouble.push(one.name + " overlaps " + list[i + 1].name); });
  const shape = calls.filter(([name]) => name === "pill_shape").at(-1)?.[1]; return { mode: document.querySelector("#pill").dataset.mode, pill, order: list.map(({ name }) => name).join(" "), spots: list.map(({ name, left }) => [name, left]), trouble, shape };`;
/** Waits until the pill has stopped, also on a busy computer. */
const settled = async (page) => { let last = "", same = 0; for (let i = 0; i < 40 && same < 3; i++) { await sleep(120); const now = await page.run(`const b = document.querySelector("#pill").getBoundingClientRect(); return [b.left, b.top, b.width, b.height, ...[...document.querySelectorAll(".area")].map((n) => getComputedStyle(n).opacity + n.getBoundingClientRect().left)].join()`); same = now === last ? same + 1 : 0; last = now; } return page.run(seen); };
const hover = (page, on) => page.run(`document.querySelector("#pill").dispatchEvent(new PointerEvent("pointer${on ? "enter" : "leave"}", { pointerType: "mouse" }))`);

if (part("pill")) for (const scheme of ["dark", "light"]) { // one at a time: a page behind another one does not move
  const page = await open("panel.html", "panel-0", 1400, 490, {}, scheme), clip = { x: 60, y: 0, width: 1280, height: 70, scale: 2 };
  const rest = await settled(page); await page.shot(`i-rest-${scheme}`, clip);
  const middle = ({ pill }) => Math.abs((pill.left + pill.right) / 2 - 700) < 0.6;
  ok(`${scheme}: at rest only the middle part`, rest.mode === "rest" && rest.order === "clock music weather openbot limits" && !rest.trouble.length && middle(rest) && Math.round(rest.pill.top) === 10 && rest.pill.height === 40, `${rest.order} ${Math.round(rest.pill.width)} ${rest.trouble}`);
  ok(`${scheme}: the window is told the same shape`, rest.shape && Math.abs(rest.shape.shape.width - rest.pill.width) < 1 && rest.shape.shape.rest === rest.shape.shape.width && !rest.shape.shape.flying && rest.shape.marks.cover && rest.shape.marks.clock, JSON.stringify(rest.shape));
  await hover(page, true); await sleep(150); const peek = await settled(page); await page.shot(`i-peek-${scheme}`, clip);
  ok(`${scheme}: everything under the pointer`, peek.mode === "peek" && peek.order === "start search assistant clock music weather openbot limits github meters tray notices status" && !peek.trouble.length && Math.abs(peek.pill.left - 8 - peek.shape.shape.reach[0] - 700) < 1.1 && Math.abs(peek.pill.right + 8 - peek.shape.shape.reach[2] - 700) < 1.1, `${peek.order} ${Math.round(peek.pill.width)} ${peek.trouble} ${peek.shape.shape.reach}`);
  ok(`${scheme}: nothing runs away from the pointer`, rest.spots.every(([name, left]) => Math.abs(left - peek.spots.find(([other]) => other === name)[1]) < 0.6) && Math.abs((peek.pill.left + peek.pill.right) / 2 - 700 - peek.shape.shape.aside) < 0.6, JSON.stringify([rest.spots, peek.spots, peek.shape.shape.aside]));
  await hover(page, false); await sleep(350); const back = await settled(page); ok(`${scheme}: and back`, back.mode === "rest" && Math.abs(back.pill.width - rest.pill.width) < 1, back.mode);
  await page.run(`fire("covered", true)`); const mini = await settled(page); await page.shot(`i-mini-${scheme}`, clip);
  ok(`${scheme}: only the clock under somebody's window`, mini.mode === "mini" && mini.pill.width === 92 && mini.pill.height === 30 && Math.round(mini.pill.top) === 5 && !mini.order && mini.shape.shape.rest === rest.shape.shape.width, JSON.stringify(mini.pill));
  await page.run(`fire("pill-popup", { name: "music", width: 430, height: 300 })`); const under = await settled(page);
  ok(`${scheme}: hidden under what grew from it`, under.mode === "under" && under.pill.width <= 414 && !under.order, JSON.stringify(under.pill));
  await page.run(`fire("covered", false); fire("pill-popup", { name: "start", width: 660, height: 470 })`); const sunk = await settled(page); await page.shot(`i-sunk-${scheme}`, { x: 280, y: 0, width: 840, height: 490, scale: 1 });
  ok(`${scheme}: at the bottom of Start`, sunk.mode === "sunk" && Math.round(sunk.pill.bottom) === 472 && !sunk.trouble.length && sunk.order.startsWith("clock music weather"), `${sunk.order} ${JSON.stringify(sunk.pill)} ${sunk.trouble}`);
  const cut = await page.run(`const nap = (time) => new Promise((done) => setTimeout(done, time)); fire("pill-popup", null); await nap(120); fire("covered", false); await nap(30); const { shape } = calls.filter(([name]) => name === "pill_shape").at(-1)[1]; return shape`);
  ok(`${scheme}: a change on its way cuts nothing off`, cut.flying && cut.reach[3] >= 472 && cut.reach[1] <= 2, JSON.stringify(cut)); ok(`${scheme}: back after closing`, (await settled(page)).mode === "rest");
  await page.run(`fire("pill-popup", { name: "calendar", width: 690, height: 560 })`); const small = await settled(page); ok(`${scheme}: nothing sticks out from under a narrow calendar`, small.pill.width <= 326, JSON.stringify(small.pill)); await page.run(`fire("pill-popup", null)`); await settled(page);
  const touch = await page.run(`const nap = (time) => new Promise((done) => setTimeout(done, time)); const pill = document.querySelector("#pill"), tap = (type) => pill.dispatchEvent(new PointerEvent(type, { pointerType: "touch" })); tap("pointerenter"); tap("pointerleave"); await nap(120); const early = pill.dataset.mode; await nap(300); const late = pill.dataset.mode; fire("pill-popup", { name: "music", width: 430, height: 300 }); await nap(60); const open = pill.dataset.mode; fire("pill-popup", null); return [early, late, open].join()`); ok(`${scheme}: a finger unfolds it too`, touch === "rest,peek,under", touch);
  // Nothing moves under somebody's window, but the bar of another style has to come back to life.
  await page.run(`fire("covered", true)`); await settled(page); const eyes = `${box} const seen = new Set(); for (let i = 0; i < 24; i++) { seen.add([...document.querySelectorAll("#weather-icon .sky *, #openbot .bot-face *")].map((n) => getComputedStyle(n).transform + getComputedStyle(n).opacity).join()); await new Promise((done) => setTimeout(done, 100)); } return seen.size`;
  const calm = await page.run(eyes); await page.run(`fire("look", ${JSON.stringify({ style: style("macos"), docked: true, explorer: "tiles", shift: 0 })})`); await sleep(400); const lively = await page.run(eyes);
  ok(`${scheme}: still under a window, alive again in another style`, calm === 1 && lively > 4, `${calm} ${lively}`);
  logs.push(...page.log); await page.close();
}

/* ---- work on files: a ring in the pill and a line under Files ---- */
if (part("copy")) {
  const page = await open("panel.html", "panel-0", 1400, 490), rest = await settled(page);
  await page.run(`fire("files-progress", 42)`); const now = await settled(page); await sleep(300); await page.shot("i-copy", { x: 60, y: 0, width: 1280, height: 70, scale: 2 });
  const ring = await page.run(`${box} const n = document.querySelector("#copying"), b = box(n), pill = box("#pill"), last = box('[data-piece="limits"]'); return { said: n.title || document.querySelector(".tip")?.textContent, inside: b.width > 20 && b.right <= pill.right - 4 && b.left >= last.right, dash: getComputedStyle(n.querySelector(".part")).strokeDasharray }`);
  ok("a ring in the pill while files are copied", ring.inside && ring.said === "Praca na plikach: 42%" && ring.dash.startsWith("0.42") && now.pill.width > rest.pill.width + 20 && !now.trouble.length, JSON.stringify(ring));
  await page.run(`fire("files-progress", null)`); ok("and gone afterwards", Math.abs((await settled(page)).pill.width - rest.pill.width) < 1); logs.push(...page.log); await page.close();
  const shelf = (id) => look("bar.html", { items: [{ name: "Pliki", target: "dockyard:files", also: [] }, { name: "Notatnik", target: "C:\\n.exe", also: [] }], groups: [], look: { style: style(id), docked: true }, icon: icon("#4a8fe0") }, "bar", 600, 200, "dark");
  for (const [id, wanted] of [["island", true], ["macos", false]]) {
    const dock = await shelf(id); await dock.run(`fire("files-progress", 42)`); await sleep(200); await dock.shot(`i-copy-${id}`);
    const line = await dock.run(`return [...document.querySelectorAll(".app")].map((n) => getComputedStyle(n, "::after").content !== "none" && getComputedStyle(n, "::after").height).join()`);
    ok(`${id}: the line under Files ${wanted ? "only" : "is not there"}`, line === (wanted ? "3px,false" : "false,false"), line); logs.push(...dock.log); await dock.close();
  }
}

/* ---- what grows out of the pill ---- */
const NAMES = "Aparat,Blender,Figma,Discord,Firefox,GIMP,Kalkulator,Kalendarz,Mapy,Notatnik,OBS Studio,Paint,Photos,Poczta,PowerShell,Slack,Spotify,Steam,Terminal,Visual Studio Code,VLC,Word,Wycinanie,Zdjęcia,Zegar".split(",");
const programs = NAMES.map((name, i) => ({ name, target: `app-${i}`, used: i % 2 ? 900 - i * 20 : 0 }));
const seed = { width: 458, height: 40, top: 0, marks: { cover: [-160, 14, 32, 32], clock: [-210, 21, 33, 18] } };
const music = { ...answers().music_state, others: false };
const at = (more, hour, minute = 0) => { const day = new Date(); day.setDate(day.getDate() + more); const two = (n) => String(n).padStart(2, "0"); return `${day.getFullYear()}-${two(day.getMonth() + 1)}-${two(day.getDate())}T${two(hour)}:${two(minute)}:00`; };
const event = (calendar, title, start, end, place = null, meeting = null) => ({ calendar, title, place, meeting, start, end, whole: false });
const plan = [event(1, "Przegląd tygodnia", at(1, 9), at(1, 10), "Sala na trzecim piętrze", "https://meet.google.com/abc-defg-hij"), event(2, "Obiad u babci", at(1, 14), at(1, 16, 30), "Lipowa 8"), event(1, "Telefon do biura", at(2, 11, 15), at(2, 11, 45)), event(2, "Narty", at(3, 8), at(3, 18), "Szczyrk")];
const sound = { output: { level: 62, muted: false }, input: { level: 80, muted: false }, outputs: [{ id: "a", name: "Głośniki", adapter: "Realtek", current: true }], inputs: [{ id: "m", name: "Mikrofon", adapter: "USB Audio", current: true }], apps: [{ id: "x", name: "Discord", target: "x", level: 70, muted: false }] };
const seenQuick = { sound, network: { kind: "wired", name: "Sieć", access: "internet", vpn: null, wifi: { on: false, blocked: false, networks: [] } }, bluetooth: { on: true, devices: [{ name: "Słuchawki", connected: true }] }, screens: [{ id: "1", name: "Monitor główny", level: 70 }], battery: null };
const hourly = Array.from({ length: 12 }, (_, i) => new Date(Date.UTC(2026, 11, 28, 14 + i)).toISOString().slice(0, 16));
const week = Array.from({ length: 7 }, (_, i) => new Date(Date.UTC(2026, 11, 28 + i)).toISOString().slice(0, 10));
const ahead = (() => { const all = forecast(); Object.assign(all.data.current, { wind_speed_10m: 14, relative_humidity_2m: 81 }); Object.assign(all.data, { hourly: { time: hourly, temperature_2m: [-3, -3, -4, -5, -6, -6, -7, -8, -8, -7, -7, -6], weather_code: hourly.map((_, i) => (i % 4 ? 73 : 3)), is_day: hourly.map((_, i) => Number(i < 3)) }, daily: { time: week, weather_code: [73, 3, 2, 0, 61, 71, 3], temperature_2m_min: [-8, -6, -5, -7, -2, 0, -1], temperature_2m_max: [-3, -1, 1, 0, 3, 4, 2], precipitation_probability_max: [70, 20, 5, 0, 80, 40, 10] } }); return all; })();
const POPUPS = {
  start: { size: [660, 470], answers: { list_apps: programs, recent_files: ["Umowa.docx", "Budżet 2027.xlsx", "plakat.png", "notatki.txt"].map((name) => ({ name, target: `C:\\Dokumenty\\${name}` })), user: { name: "Ania", picture: null }, center_state: all, groups: [{ target: "app-3", windows: [{ id: 1, title: "Discord" }] }, { target: "app-19", windows: [] }], launchpad_state: { slots: [{ name: "Folder", items: ["app-17", "app-1", "app-20"] }, { target: "app-2" }, { name: "Folder", items: ["app-4", "app-5"] }] } } },
  music: { size: [430, 420], answers: { music_state: music } },
  calendar: { size: [690, 560], answers: { weather: ahead } },
  "calendar with a plan": { size: [690, 560], answers: { weather: ahead, calendars_state: { calendars: [calendarOf(1, "Praca", "accent", { seen: Date.now() / 1000 - 300 }), calendarOf(2, "Dom", "amber", { seen: Date.now() / 1000 - 300 })], most: 8 }, calendar_events: plan } },
  "calendar alone": { size: [690, 560], answers: { weather: null } },
  quick: { size: [400, 640], answers: { quick_state: seenQuick } },
  weather: { size: [360, 464], answers: { weather: ahead } },
};
/** The card, what of it can be seen now, and where the things that fly are. */
const card = `${box} const body = document.body, clip = getComputedStyle(body).clipPath; return { body: box(body), clip, opacity: Number(getComputedStyle(body).opacity), fly: Object.fromEntries([...document.querySelectorAll("[data-fly]")].filter((n) => n.checkVisibility()).map((n) => [n.dataset.fly, box(n)])), wide: document.documentElement.scrollWidth };`;
if (part("popups")) for (const [name, { size: [width, height], answers: more }] of Object.entries(POPUPS).filter(([name]) => !process.argv[3] || name === process.argv[3])) for (const scheme of ["dark", "light"]) {
  const file = name.split(" ")[0], page = await open(`${file}.html`, file, width + 16, height + 20, { answers: { ...more, popup_corner: [(2560 - width) / 2 - 8, 0] } }, scheme);
  await page.run(`fire("grow", ${JSON.stringify(seed)}); fire("open", "${file}")`);
  const first = await page.run(card); await sleep(130); await page.shot(`i-${name.replaceAll(" ", "-")}-${scheme}-way`); await sleep(1200); const last = await page.run(card); await page.shot(`i-${name.replaceAll(" ", "-")}-${scheme}`);
  ok(`${name} ${scheme}: grows from the pill`, parseFloat(first.clip.split(" ")[2]) > 100 && first.clip !== last.clip && last.opacity === 1 && last.wide <= width + 16, `${first.clip} -> ${last.clip}`);
  if (name === "start") {
    const inside = await page.run(`const names = []; for (const i of [0, 1]) { [...document.querySelectorAll(".entry")].filter((n) => n.querySelector(".bunch"))[i].click(); names.push([...document.querySelectorAll(".entry")].map((n) => n.textContent.trim()).join("+")); document.querySelector(".back").click(); } return names`);
    ok(`${name} ${scheme}: two groups with one name`, inside.join() === "Steam+Blender+VLC,Firefox+GIMP", inside.join());
    const ask = await page.run(`${box} const nap = (time) => new Promise((done) => setTimeout(done, time)); const n = [...document.querySelectorAll("[data-power]")].at(-1); n.click(); await nap(350); const s = getComputedStyle(n, "::after"), b = box(n), tall = parseFloat(s.height) + parseFloat(s.paddingTop) + parseFloat(s.paddingBottom); return { bottom: b.bottom - parseFloat(s.bottom), tall, free: box(document.body).bottom - 48, opacity: s.opacity, said: s.content }`); await page.shot(`i-start-${scheme}-power`);
    ok(`${name} ${scheme}: the question about turning off is above the pill`, ask.bottom <= ask.free && ask.opacity === "1" && ask.said.includes("?"), JSON.stringify(ask)); await page.run(`document.activeElement?.blur()`);
  }
  if (name === "calendar") {
    const under = await page.run(`${box} const dots = [...document.querySelectorAll("#curve text")].map((n) => { const b = box(n); return (b.left + b.right) / 2; }), hours = [...document.querySelectorAll("#times time")].map((n) => { const b = box(n); return (b.left + b.right) / 2; }); return { dots, hours, said: document.querySelector("#times").textContent }`);
    ok(`${name} ${scheme}: every hour under its own temperature`, under.dots.length === 4 && under.dots.every((x, i) => Math.abs(x - under.hours[i]) < 1.5), JSON.stringify(under));
  }
  const from = first.fly.cover; if (name === "music") ok(`${name} ${scheme}: the cover flies from the pill`, Math.abs(from.left - (width / 2 + 8 - 160)) < 8 && Math.abs(from.height - 32) < 6 && Math.round(last.fly.cover.width) === 104, JSON.stringify([from, last.fly.cover]));
  await page.run(`fire("close")`); await sleep(260); const gone = await page.run(card); ok(`${name} ${scheme}: and goes back into it`, gone.opacity === 0, gone.clip);
  await page.run(`fire("grow", ${JSON.stringify(seed)}); fire("open", "${file}")`); await sleep(1300); const again = await page.run(card); ok(`${name} ${scheme}: the second time the same`, again.opacity === 1 && again.clip === last.clip && again.body.height === last.body.height);
  logs.push(...page.log); await page.close();
}

/* ---- messages of agents ---- */
if (part("notes")) {
  const note = (number, id, kind, text = null) => ({ number, id: `id-${id}`, name: id, kind, text });
  const page = await open("openbot-notice.html", "openbot-notice", 486, 350, { answers: { openbot_notes: [note(1, "Ada", "answer", "Raport gotowy. Znalazłam trzy sprawy, które warto sprawdzić jeszcze dziś.")] } });
  await sleep(500); const s = await page.run(`${box} return { note: box(".note"), reply: box(".reply"), told: calls.filter(([n]) => n === "openbot_notes_shape").at(-1)[1].height }`); await page.shot("i-note");
  ok("a message under the pill has a place to reply", Math.round(s.note.top) === 10 && s.note.width === 470 && s.reply.bottom < s.note.bottom && s.reply.height === 38 && Math.abs(s.told - s.note.height) < 1, JSON.stringify(s));
  await page.send("Emulation.setDeviceMetricsOverride", { width: 276, height: 520, screenWidth: 2560, screenHeight: 1440, deviceScaleFactor: 1, mobile: false }); await sleep(250);
  const slim = await page.run(`${box} return { note: box(".note").height, told: calls.filter(([n]) => n === "openbot_notes_shape").at(-1)[1].height }`); ok("a narrower note tells its new height", slim.note > s.note.height + 10 && Math.abs(slim.told - slim.note) < 1, JSON.stringify(slim));
  const went = await page.run(`document.querySelector(".reply").click(); return calls.filter(([n]) => n === "openbot_show" || n === "openbot_note_gone").map(([n, a]) => n + (a.agent ?? a.number)).join()`);
  ok("and the reply opens the conversation", went === "openbot_showid-Ada,openbot_note_gone1", went);
  await page.run(`fire("openbot-notes", [${JSON.stringify(note(2, "Kuba", "finished"))}])`); await sleep(500); ok("nothing to reply to a finished work", await page.run(`return !document.querySelector(".note:not(.gone) .reply")`));
  logs.push(...page.log); await page.close();
}

/* ---- living backgrounds ---- */
const rows = [["wave"], ["aurora"], ["light"], ["weather", 0, 1], ["weather", 0, 0], ["weather", 2, 1], ["weather", 3, 1], ["weather", 45, 1], ["weather", 63, 1], ["weather", 73, 0], ["weather", 95, 1]];
/** How much of the canvas is painted, and a number that changes with the picture. */
const paint = `const c = document.querySelector("#life"), d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data; let full = 0, sum = 0; for (let i = 3; i < d.length; i += 4) { if (d[i]) full++; sum = (sum * 31 + d[i] + d[i - 1]) % 1e9; } return { full: full / (d.length / 4), sum };`;
if (part("life")) for (const [life, code, day] of rows.filter((row) => !process.argv[3] || row.join("-") === process.argv[3])) {
  const name = [life, code, day].filter((one) => one !== undefined).join("-");
  const page = await open("panel.html", "panel-0", 1400, 490, { style: island({ life }), code, day }), big = await open("music.html", "music", 446, 440, { style: island({ life }), code, day, answers: { music_state: music, popup_corner: [1057, 0] } });
  await big.run(`fire("open", "music")`); await sleep(900); await big.shot(`i-life-${name}-big`, { x: 0, y: 0, width: 446, height: 280 });
  const still = life === "weather" && code === 0 && day === 1, painted = async () => [await page.run(paint), await big.run(paint)]; await painted(); await sleep(60); // the first reading moves the canvas to the processor, which rounds colours in its own way
  const [one, large] = await painted(); await page.shot(`i-life-${name}`, { x: 460, y: 0, width: 480, height: 60 }); await sleep(700);
  let [two, larger] = await painted(); for (let i = 0; i < 6 && !still && (one.sum === two.sum || large.sum === larger.sum); i++) { await sleep(500); [two, larger] = await painted(); } // the page behind the other one gets a beat only now and then
  ok(`${name}: painted, and moves only when there is a reason`, one.full > 0.005 && large.full > 0.005 && (one.sum === two.sum) === still && (large.sum === larger.sum) === still, JSON.stringify([one, two, large, larger].map(({ full, sum }) => [Math.round(full * 100), sum])));
  if (life === "wave") { for (const each of [page, big]) await each.run(`fire("music", { starting: false, track: { ...answers.music_state.track, playing: false } })`); await sleep(2600); let quiet = false;
    for (let i = 0; i < 6 && !quiet; i++) { const before = await painted(); await sleep(1100); quiet = (await painted()).every(({ sum }, k) => sum === before[k].sum); }
    ok("the wave rests with the music", quiet); }
  logs.push(...page.log, ...big.log); await page.close(); await big.close();
}

/* ---- choosing it in Dockyard Center ---- */
if (part("center")) for (const scheme of ["dark", "light"]) {
  const page = await centre(undefined, { scheme, more: { weather: forecast(73, 1) } }), dark = scheme === "dark";
  await page.run(`window.press = (text) => [...document.querySelectorAll("#page button")].find((n) => n.offsetParent && n.textContent === text).click(); window.nap = (ms) => new Promise((r) => setTimeout(r, ms));
    window.sent = () => { const last = calls.filter(([n]) => n === "styles_change").at(-1)?.[1].style; return last && { island: last.bar.island, edge: last.bar.edge, look: last.bar.look, life: last.life, glass: last.glass, tint: [last.colors.dark.tint, last.colors.light.tint], apps: last.dock.apps }; };
    window.now = () => { const box = (n) => { const b = n.getBoundingClientRect(); return [b.left, b.right].map(Math.round); }, stage = document.querySelector("#stage"), [side, core] = [...stage.querySelectorAll(".run:not([hidden])")].map(box), at = (name) => box(stage.querySelector('[data-piece="' + name + '"]')); const shown = [...stage.querySelectorAll(".bar [data-piece]:not([hidden])")].map(box).sort((a, b) => a[0] - b[0]);
      return { look: stage.dataset.look, middle: Math.abs(side[0] + side[1] - box(stage)[0] - box(stage)[1]), inside: shown[0][0] >= side[0] && shown.at(-1)[1] <= side[1], apart: shown.every(([left], i) => !i || left >= shown[i - 1][1] - 1), core: [at("clock"), at("limits")].every(([a, b]) => a >= core[0] && b <= core[1]) && at("start")[1] <= core[0] + 9 && at("status")[0] >= core[1] - 9, alive: getComputedStyle(stage.querySelector(".alive")).display }; };`);
  await page.shot(`i-center-${scheme}-styles`);
  await page.run(`document.querySelector('.use[data-id="island"]').click(); await nap(900)`); const s = await page.run(`return now()`); await page.shot(`i-center-${scheme}`);
  ok(`Center ${scheme}: the pill on the preview, with its sides paler`, s.look === "island" && s.middle <= 2 && s.inside && s.apart && s.core && s.alive !== "none", JSON.stringify(s));
  await page.run(`press("Kolory i szkło"); await nap(200); press("${dark ? "Grafit" : "Perła"}"); await nap(300)`); let t = await page.run(`return sent()`); await page.shot(`i-center-${scheme}-colours`);
  ok(`Center ${scheme}: graphite`, t.glass === 94 && t.tint.join() === "#181a20,#e6e9ee" && t.island, JSON.stringify(t));
  t = await page.run(`press("Szkło"); await nap(300); return sent()`); ok(`Center ${scheme}: glass is what the style had`, t.glass === 58 && !t.tint[0] && !t.tint[1], JSON.stringify(t));
  t = await page.run(`press("Zorza"); await nap(300); return sent()`); ok(`Center ${scheme}: another background`, t.life === "aurora" && t.island, JSON.stringify(t));
  await page.run(`press("Układ"); await nap(200)`); await page.shot(`i-center-${scheme}-layout`);
  t = await page.run(`press("Jeden pas"); await nap(300); return sent()`); ok(`Center ${scheme}: the pill stretched to the whole edge`, !t.island && t.look === "strip" && t.edge === "top" && t.apps, JSON.stringify(t));
  t = await page.run(`press("Pigułka"); await nap(300); return sent()`); ok(`Center ${scheme}: and a pill again`, t.island && t.look === "strip", JSON.stringify(t));
  await page.run(`document.querySelector('.use[data-id="dockyard"]') || 0; press("Style"); await nap(100); document.querySelector('.use[data-id="dockyard"]').click(); await nap(300); press("Układ"); await nap(150); press("Pigułka"); await nap(300)`); t = await page.run(`return sent()`);
  ok(`Center ${scheme}: from the bar at the bottom it goes to the top`, t.island && t.edge === "top" && t.look === "strip", JSON.stringify(t));
  logs.push(...page.log); await page.close();
}

const errors = logs.filter((line) => !line.includes("favicon.ico") && !line.startsWith("Canvas2D: Multiple readback")); ok("no errors on the pages", !errors.length, errors.join("\n"));
end();
