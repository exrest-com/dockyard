// The weather settings of Dockyard Center (ui/center-weather.js) on a page of their own: the sample, what stands next to the degrees, the unit,
// the parts of the pop-up, and searching for a place with late answers, refusals and location turned off.
import { end, look, sleep } from "./preview.mjs"; import { all, answers, weathered } from "./computer.mjs";
const ok = (name, good, extra = "") => { console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(extra)); if (!good) process.exitCode = 1; };
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const logs = [];
const TOWNS = { "Łódź": [["Łódź", "łódzkie, Polska"], ["Łódź", "wielkopolskie, Polska"]], "Wro": [["Wronki", "wielkopolskie, Polska"]], "Wrocław": [["Wrocław", "dolnośląskie, Polska"]], many: Array.from({ length: 6 }, (_, i) => [`Miejscowość ${i + 1}`, "województwo zachodniopomorskie, Polska"]) };

/** The building blocks are the ones of ui/center.js. */
const SETUP = `
  document.head.innerHTML = ["theme", "popup", "sky", "center", "center-tabs", "center-weather"].map((name) => '<link rel="stylesheet" href="/' + name + '.css">').join("");
  document.body.outerHTML = '<body class="glass"><main><div id="page"><div class="page"><div class="tab-page"></div></div></div></main></body>'; document.body.style.opacity = 1;
  const { el, paintGlass } = await import("/common.js"); paintGlass({ width: innerWidth, height: innerHeight });
  const row = (name, about, icon, control) => { const flips = control?.type === "checkbox", box = el(!control ? "button" : flips ? "label" : "div", "card"), text = el("span"); box.innerHTML = '<svg viewBox="0 0 20 20" aria-hidden="true">' + icon + "</svg>"; text.append(el("b", "", { textContent: name }), el("small", "", { textContent: about })); box.append(text, ...(control ? [control] : [])); return box; };
  const group = (title, nodes, look = "cards") => { const [box, rows] = [el("section", "group"), el("div", look)]; rows.append(...nodes); box.append(el("h2", "", { textContent: title }), rows); return box; };
  const option = (name) => { const input = el("input", "", { type: "checkbox", ariaLabel: name, disabled: true }); input.setAttribute("role", "switch"); return input; };
  window.said = []; towns = ${JSON.stringify(TOWNS)};
  window.weather = (await import("/center-weather.js")).createWeather({ row, group, option, say: (text) => said.push(text) });
  document.querySelector(".tab-page").append(weather.node);
  __TAURI__.event.listen("place", () => weather.ask());
  await Promise.all([...document.querySelectorAll("link")].map((link) => link.sheet || new Promise((r) => (link.onload = r))));
  await weather.ask(); await new Promise((r) => setTimeout(r, 200));`;
const TOOLS = `const $ = (what) => document.querySelector(what), rest = (ms = 80) => new Promise((r) => setTimeout(r, ms)), sent = (name) => calls.filter(([one]) => one === name).map(([, args]) => args);
  const tile = (name) => document.querySelectorAll(".fact")[["nothing", "text", "feels", "place", "range", "rain"].indexOf(name)], type = (text) => { const n = $(".weather-finder input"); n.value = text; n.dispatchEvent(new Event("input", { bubbles: true })); };
  const press = (key, on = document.activeElement) => on.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true })), open = () => !$(".weather-finder").hidden, found = () => [...document.querySelectorAll(".found button")].map((n) => n.firstChild.data);
  const pill = () => $(".sample-pill").innerText.replaceAll("\\n", " "), where = () => $(".weather-top > .card small").textContent, note = () => $(".weather-finder p").textContent, change = $(".weather-top > .card .quiet"), flip = (at) => document.querySelectorAll('.weather-set [role="switch"]')[at];
  const pressed = () => [...document.querySelectorAll('.weather-set [aria-pressed="true"]')].map((n) => n.firstChild.textContent ?? n.textContent);`;
async function open({ width = 890, height = 560, scheme = "dark", more = {}, before = "" } = {}) {
  const page = await look("theme.css", { ...answers(all), ...more }, "center", width, height, scheme);
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `(${weathered})();${before}` });
  await page.go("", 200); await page.run(SETUP);
  return { ...page, run: (code) => page.run(TOOLS + code) };
}
const done = async (page) => { logs.push(...page.log); await page.close(); };
/** Nothing sticks out, and no text is cut in half without an ellipsis. */
const tidy = `const home = $(".weather-set").getBoundingClientRect(), out = [];
  for (const n of document.querySelectorAll(".weather-set *")) { const b = n.getBoundingClientRect(); if (b.width && !n.closest("svg, .sky") && (b.left < home.left - 1 || b.right > home.right + 1)) out.push(n.className || n.tagName); if (b.width && n.matches("b, small, button") && n.scrollWidth > n.clientWidth + 1) out.push("cut: " + n.textContent); }
  return out;`;

{ // ---- the look ----
  for (const [name, width, height, scheme] of [["wide-dark", 890, 460, "dark"], ["wide-light", 890, 460, "light"], ["middle", 640, 460, "dark"], ["narrow-dark", 500, 760, "dark"], ["narrow-light", 400, 780, "light"]]) {
    const page = await open({ width, height, scheme });
    const seen = await page.run(tidy), columns = await page.run(`return [getComputedStyle($(".weather-top")).gridTemplateColumns.split(" ").length, getComputedStyle($(".weather-pair")).gridTemplateColumns.split(" ").length]`);
    ok(`the look, ${name}`, !seen.length && same(columns, width > 600 ? [2, 2] : [1, 1]), [seen, columns]); await page.shot(`cw-${name}`);
    await page.run(`change.click(); type("many"); await rest(400); $(".found button").focus()`); await page.shot(`cw-${name}-search`);
    ok(`searching, ${name}`, !(await page.run(tidy)).length && (await page.run(`return found().length`)) === 6, await page.run(tidy)); await done(page);
  }
}
{ // ---- the choices ----
  const page = await open();
  const start = await page.run(`return [pill(), where(), pressed(), [...document.querySelectorAll(".fact small")].map((n) => n.textContent), [...document.querySelectorAll('[role="switch"]')].map((n) => [n.checked, n.disabled])]`);
  ok("at first everything is as it is saved", same(start, ["3° Pochmurno", "Przykładowo · mazowieckie, Polska", ["Opis pogody", "°C"], ["Same stopnie", "Pochmurno", "Odczuwalna 1°", "Przykładowo", "od −3° do 5°", "Opady 20%"], Array(4).fill([true, false])]), start);
  const seen = [];
  for (const value of ["nothing", "feels", "place", "range", "rain", "text"]) seen.push(await page.run(`tile(${JSON.stringify(value)}).click(); const at = pill(); await rest(); return [${JSON.stringify(value)}, sent("weather_option").at(-1).beside, at, pill(), pressed()[0]]`));
  ok("every button next to the degrees", same(seen.map(([want, sent, at, after]) => want === sent && at === after && at), ["3°", "3° Odczuwalna 1°", "3° Przykładowo", "3° od −3° do 5°", "3° Opady 20%", "3° Pochmurno"]), seen);
  const warm = await page.run(`tile("range").click(); [...document.querySelectorAll(".segment button")][1].click(); await rest(); return [pill(), sent("weather_option").at(-1), pressed(), $(".weather-side > .card small").textContent, tile("feels").querySelector("small").textContent]`);
  ok("Fahrenheit changes every number", same(warm, ["38° od 27° do 42°", { unit: "fahrenheit" }, ["Zakres na dziś", "°F"], "Wiatr w milach na godzinę", "Odczuwalna 34°"]), warm); await page.shot("cw-fahrenheit");
  const parts = await page.run(`for (const at of [0, 1, 2, 3]) { flip(at).click(); await rest(); } return [sent("weather_option").slice(-3), sent("show_place"), [...document.querySelectorAll('[role="switch"]')].map((n) => n.checked)]`);
  ok("the switches of the pop-up", same(parts, [[{ details: false }, { hours: false }, { days: false }], [{ on: false }], Array(4).fill(false)]), parts);
  // Two quick clicks: an answer about the first one must not come back over the second.
  const quick = await page.run(`slowly.weather_option = 120; tile("nothing").click(); await rest(60); tile("rain").click(); const seen = new Set(); for (let i = 0; i < 40; i++) { seen.add(pressed()[0]); await rest(10); } slowly.weather_option = 0; return [...seen]`);
  ok("two quick clicks do not blink", same(quick, ["Szansa opadów"]), quick);
  const refused = await page.run(`denied.weather_option = "Nie udało się zapisać ustawień"; tile("nothing").click(); await rest(); denied = {}; return [pressed()[0], pill(), said.at(-1)]`);
  ok("a refusal goes back and says why", same(refused, ["Szansa opadów", "38° Opady 20%", "Nie udało się zapisać ustawień"]), refused); await done(page);
}
{ // ---- the place ----
  const page = await open();
  await page.run(`window.escaped = 0; addEventListener("keydown", ({ key }) => key === "Escape" && (escaped += 1))`);
  const opened = await page.run(`const before = open(); change.click(); return [before, open(), document.activeElement.placeholder, change.ariaExpanded, change.textContent]`);
  ok("the search opens on a click", same(opened, [false, true, "Wpisz miejscowość", "true", "Zamknij"]), opened);
  const away = await page.run(`type("Łódź"); await rest(400); const had = found().length; press("Escape"); return [had, open(), escaped, document.activeElement === change, change.textContent, (change.click(), found().length), $(".weather-finder input").value]`);
  ok("Escape closes only the search and forgets it", same(away, [2, false, 0, true, "Zmień", 0, ""]), away);
  const late = await page.run(`slowly.Wro = 500; type("Wro"); await rest(300); type("Wrocław"); await rest(700); return [sent("find_place").slice(-2), found()]`);
  ok("a late answer does not cover the newer one", same(late, [["Wro", "Wrocław"], ["Wrocław"]]), late);
  const none = await page.run(`type("Xyz"); await rest(400); const none = note(); denied.find_place = "Brak połączenia z serwisem pogodowym"; type("Xyzz"); await rest(400); const broken = note(); denied = {}; return [none, broken]`);
  ok("nothing found, and no connection", same(none, ["Nie znam miejscowości „Xyz”.", "Brak połączenia z serwisem pogodowym"]), none);
  const chosen = await page.run(`type("Łódź"); await rest(400); slowly.weather = 200; document.querySelectorAll(".found button")[1].click(); await rest(100); const between = [open(), where(), Boolean($(".late"))]; await rest(500); slowly.weather = 0; tile("place").click(); await rest(); return [between, sent("set_place")[0].region, Boolean($(".late")), pill()]`);
  ok("a click chooses the town", same(chosen, [[false, "Łódź · wielkopolskie, Polska", true], "wielkopolskie, Polska", false, "3° Łódź"]), chosen);
  const enter = await page.run(`change.click(); type("Wrocław"); await rest(400); $(".weather-finder").requestSubmit(); await rest(); return [open(), where()]`);
  ok("Enter chooses the first one", same(enter, [false, "Wrocław · dolnośląskie, Polska"]), enter);
  const refused = await page.run(`denied.set_place = "Nie udało się zapisać ustawień"; change.click(); type("Łódź"); await rest(400); $(".found button").click(); await rest(); denied = {}; return [open(), note(), where()]`);
  ok("a town that could not be saved", same(refused, [true, "Nie udało się zapisać ustawień", "Wrocław · dolnośląskie, Polska"]), refused);
  const OFF = "Lokalizacja jest wyłączona w Windows. Włącz ją w ustawieniach prywatności albo wpisz miejscowość.";
  const off = await page.run(`denied.my_location = ${JSON.stringify(OFF)}; $(".here").click(); await rest(); denied = {}; const button = [...document.querySelectorAll(".weather-finder > .quiet")].at(-1), shown = button.checkVisibility(); button.click(); return [note(), shown, sent("open_from_popup")]`);
  ok("location turned off in Windows", same(off, [OFF, true, [{ target: "ms-settings:privacy-location" }]]), off); await page.shot("cw-location-off");
  const gone = await page.run(`slowly.my_location = 200; const before = sent("set_place").length; $(".here").click(); const asking = note(); press("Escape", $(".weather-finder input")); await rest(350); return [asking, sent("set_place").length - before, where()]`);
  ok("a location that comes after closing is ignored", same(gone, ["Ustalam położenie…", 0, "Wrocław · dolnośląskie, Polska"]), gone);
  const own = await page.run(`slowly.my_location = 0; change.click(); $(".here").click(); await rest(200); return [open(), where()]`);
  ok("the location from Windows", same(own, [false, "Warszawa · z lokalizacji Windows"]), own); await done(page);
}
{ // ---- without a forecast ----
  const cold = await open({ more: { place_kept: { place: null, region: "", auto: false, show_place: true, options: { unit: "celsius", beside: "text", details: true, hours: true, days: true } }, weather: { place: null, show_place: true, options: {}, data: null } } });
  const fresh = await cold.run(`return [pill(), where(), change.textContent, tile("nothing").disabled]`);
  ok("a new person", same(fresh, ["Ustaw pogodę", "Nie wybrano", "Wybierz", false]), fresh); await cold.shot("cw-new"); await done(cold);
  const page = await open({ before: `{ const ask = __TAURI__.core.invoke; __TAURI__.core.invoke = async (name, args) => { if (name === "weather") throw "Brak połączenia z serwisem pogodowym"; return ask(name, args); }; }` });
  const off = await page.run(`tile("feels").click(); await rest(); return [pill(), $(".weather-sample > small").textContent, where(), pressed()]`);
  ok("without the internet the settings still work", same(off, ["Pogoda", "Brak połączenia z serwisem pogodowym", "Przykładowo · mazowieckie, Polska", ["Odczuwalna", "°C"]]), off); await page.shot("cw-offline"); await done(page);
}
{ // ---- the icon moves only while somebody looks ----
  const page = await open();
  const times = `return JSON.stringify($(".sample-icon").getAnimations({ subtree: true }).map((m) => [m.playState, m.currentTime]))`;
  const moved = async () => { const before = await page.run(times); await sleep(700); return before !== (await page.run(times)); };
  const steps = [await moved()]; await page.run(`$(".tab-page").hidden = true; await rest(200)`); await page.run(`$(".tab-page").hidden = false; await rest(400)`); steps.push(await moved());
  await page.run(`document.documentElement.classList.add("asleep"); dispatchEvent(new Event("popup-close")); await rest()`); steps.push(await moved());
  await page.run(`document.documentElement.classList.remove("asleep"); weather.ask(); await rest()`); steps.push(await moved());
  ok("the icon rests when the window is closed", same(steps, [true, true, false, true]), steps); await done(page);
}
console.log(logs.filter((l) => !l.includes("favicon"))); end();
