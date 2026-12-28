// The weather pop-up: the link to the source and choosing a town when opened normally, from settings, without the internet and by a new person.
// Then its look: every part put away in turn, at both edges of the bar, and degrees in Fahrenheit.
import { look, end, style } from "./preview.mjs";
const ok = (name, good, extra = "") => { console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(extra)); if (!good) process.exitCode = 1; };
const day = Array.from({ length: 7 }, (_, i) => `2026-12-${25 + i}`), hours = Array.from({ length: 12 }, (_, i) => `2026-12-25T${String(10 + i).padStart(2, "0")}:00`), of = (list, v) => list.map(() => v);
const data = { current: { temperature_2m: 3, apparent_temperature: 1, wind_speed_10m: 9, relative_humidity_2m: 80, weather_code: 3, is_day: 1 }, hourly: { time: hours, weather_code: of(hours, 3), is_day: of(hours, 1), temperature_2m: of(hours, 3) }, daily: { time: day, weather_code: of(day, 3), temperature_2m_min: of(day, 0), temperature_2m_max: of(day, 5), precipitation_probability_max: of(day, 20) } };
const P = await look("weather.html", { current_popup: "", place_kept: { place: "Przykładowo", show_place: true }, weather: { place: { name: "Przykładowo" }, show_place: true, data } }, "weather", 376, 484);
const see = `return { finder: !document.querySelector("#finder").hidden, report: !document.querySelector("#report").hidden, naming: document.querySelector("#naming").offsetHeight > 0, note: document.querySelector("#note").textContent }`;
await P.run(`fire("open", "weather"); await new Promise((r) => setTimeout(r, 100))`); console.log("opened normally", JSON.stringify(await P.run(see)));
// The link to the weather source: it fits in the pop-up, nothing covers it and it opens the page in the browser.
const link = await P.run(`await new Promise((r) => setTimeout(r, 400)); const n = document.querySelector("#credit"), b = n.getBoundingClientRect(), o = document.body.getBoundingClientRect(); const top = document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2) === n; n.click(); return { fits: b.bottom <= o.bottom - 4 && document.body.scrollHeight <= document.body.clientHeight, top, below: Math.round(o.bottom - b.bottom), target: calls.filter(([name]) => name === "open_from_popup").at(-1)?.[1].target }`);
console.log(link.fits && link.top && link.target === "https://open-meteo.com/" ? "ok  " : "BAD ", "link to Open-Meteo", JSON.stringify(link)); await P.shot("w-report");
await P.run(`fire("close"); fire("open", "weather"); await new Promise((r) => setTimeout(r, 200)); document.querySelector("#place").click(); await new Promise((r) => setTimeout(r, 200))`); console.log("another place", JSON.stringify(await P.run(see))); await P.shot("w-finder");
await P.run(`fire("close"); fire("open", "weather"); await new Promise((r) => setTimeout(r, 400))`); console.log("then normally again", JSON.stringify(await P.run(see))); 
const Z = await look("weather.html", { current_popup: "weather", place_kept: { place: null, show_place: true }, weather: { place: null, show_place: true, data: null } }, "weather", 376, 484); console.log("a new person", JSON.stringify(await Z.run(see)));
const logs = [...P.log];
await Promise.all([P, Z].map((page) => page.close()));

/* ---- what the pop-up shows ---- */
const usual = { unit: "celsius", beside: "text", details: true, hours: true, days: true };
const mixed = { ...data, current: { ...data.current, temperature_2m: -2.6, weather_code: 73 }, hourly: { ...data.hourly, weather_code: hours.map((_, i) => [73, 71, 3, 2][i % 4]), temperature_2m: hours.map((_, i) => -3 + i / 2) }, daily: { ...data.daily, weather_code: [73, 71, 3, 2, 1, 61, 95], temperature_2m_min: [-5, -7, -3, 0, 1, 2, 4], temperature_2m_max: [-1, -2, 1, 4, 6, 7, 9], precipitation_probability_max: [90, 60, 10, 0, 5, 80, 95] } };
const measure = `const shown = (id) => document.querySelector(id).offsetHeight > 0, box = (id) => document.querySelector(id).getBoundingClientRect(), card = document.body.getBoundingClientRect(), link = box("#credit");
  return { details: shown("#details"), hours: shown("#hours"), days: shown("#days"), high: Math.round(card.height), top: Math.round(card.top), below: Math.round(innerHeight - card.bottom), spare: Math.round(card.bottom - link.bottom), fits: document.body.scrollHeight <= document.body.clientHeight + 1 && link.bottom < card.bottom && link.height > 0, sky: box("#scene").bottom <= card.bottom + 1, temp: document.querySelector("#temp").textContent, about: document.querySelector("#details").textContent, last: document.querySelector("#days li:last-child .high").textContent }`;
const whole = {};
for (const [edge, id] of [["bottom", "dockyard"], ["top", "macos"]]) for (const [name, off] of [["everything", {}], ["no details", { details: false }], ["no hours", { hours: false }], ["no days", { days: false }], ["only days", { details: false, hours: false }], ["only hours", { details: false, days: false }], ["only now", { details: false, hours: false, days: false }]]) {
  const answer = { place: { name: "Przykładowo" }, show_place: true, options: { ...usual, ...off }, data: mixed };
  const page = await look("weather.html", { current_popup: "weather", weather: answer, look: { style: style(id), docked: id === "macos" } }, "weather", 376, 484, edge === "top" && name !== "everything" ? "light" : "dark");
  const seen = await page.run(measure);
  whole[edge] ??= seen.high;
  const parts = ["details", "hours", "days"].every((part) => seen[part] === (off[part] ?? true));
  // The card stays by the bar: 10 px from the edge of the window next to it, and the space is left on the other side.
  const by = (edge === "top" ? seen.top : seen.below) === 10;
  ok(`${name}, bar at the ${edge}`, parts && by && seen.fits && seen.sky && seen.spare <= 16 && (name === "everything" || seen.high < whole[edge]), seen);
  await page.shot(`w-${edge}-${name.replaceAll(" ", "-")}`);
  logs.push(...page.log); await page.close();
}

/* ---- Fahrenheit, and a change made in Dockyard Center next to the open pop-up ---- */
const page = await look("weather.html", { current_popup: "weather", weather: { place: { name: "Przykładowo" }, show_place: true, options: usual, data: mixed } }, "weather", 376, 484);
await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `{ window.next = null; const ask = __TAURI__.core.invoke; __TAURI__.core.invoke = async (name, args) => { if (name === "find_place") { calls.push([name, args]); await new Promise((r) => setTimeout(r, towns[args.query])); return [{ name: args.query, region: "Polska", latitude: 1, longitude: 2 }]; } const answer = await ask(name, args); return name === "weather" && next ? { ...answer, options: next } : answer; }; }` });
await page.go("", 700);
const before = await page.run(measure);
await page.run(`next = ${JSON.stringify({ ...usual, unit: "fahrenheit", hours: false })}; fire("place"); await new Promise((r) => setTimeout(r, 200))`);
const after = await page.run(measure);
ok("degrees and wind in Celsius", before.temp === "−3°" && before.about.includes("wiatr 9 km/h") && before.last === "9°", before);
ok("a change shows at once, in Fahrenheit", after.temp === "27°" && after.about === "Odczuwalna 34° · wiatr 6 mph · wilgotność 80%" && after.last === "48°" && !after.hours && after.high < before.high, after);
await page.shot("w-fahrenheit");
await page.run(`document.querySelector("#place").click(); const asked = calls.filter(([n]) => n === "weather").length; fire("place"); await new Promise((r) => setTimeout(r, 100)); window.same = calls.filter(([n]) => n === "weather").length === asked && !document.querySelector("#finder").hidden`);
ok("a change does not interrupt choosing a town", await page.run(`return same && document.body.offsetHeight === innerHeight - 20`), await page.run(`return document.body.offsetHeight`));
// Searching: only the answer to the last question counts, and a chosen town goes to the program.
await page.run(`window.towns = { wro: 300, wroc: 40 }; window.type = (text) => { const n = document.querySelector("#search"); n.value = text; n.dispatchEvent(new Event("input")); }; type("wro"); await new Promise((r) => setTimeout(r, 280)); type("wroc"); await new Promise((r) => setTimeout(r, 650));`);
const found = await page.run(`return [...document.querySelectorAll("#places button")].map((n) => n.innerText)`);
ok("a late answer does not cover the newer one", found.join("|") === "wroc\nPolska", found);
await page.run(`document.querySelector("#places button").click(); await new Promise((r) => setTimeout(r, 200))`);
ok("a click chooses the town and shows the forecast", await page.run(`return calls.find(([n]) => n === "set_place")?.[1].place.name === "wroc" && document.querySelector("#finder").hidden && !document.querySelector("#report").hidden`));
logs.push(...page.log);
console.log(logs.filter((l) => !l.includes("favicon"))); end();
