// The pop-up with Windows notifications: groups, long texts, taking them away with the mouse and the keyboard, what it says without a list, both edges of the screen and both themes.
import { look, end, style, sleep } from "./preview.mjs";
let bad = 0;
const ok = (what, right, seen) => { if (!right) bad++; console.log(right ? "ok  " : "BAD ", what, JSON.stringify(seen)); };
const top = { look: { style: style("macos"), docked: true, explorer: "columns" } };
const NOW = new Date(2026, 11, 23, 18, 30).getTime(), ago = (minutes) => NOW - minutes * 60_000, on = (day, hour, minute, month = 11, year = 2026) => new Date(year, month, day, hour, minute).getTime();
/** Every page thinks it is Wednesday, 23 December 2026, half past six in the evening. The page can move it with `ahead`, in milliseconds. */
const still = `{ const Real = Date; window.ahead = 0; const now = () => ${NOW} + ahead; window.Date = class extends Real { constructor(...a) { super(...(a.length ? a : [now()])); } static now() { return now(); } }; }`;
let last = 0;
const note = (when, title, text = "", fresh = false) => ({ id: ++last, when, title, text, fresh });
const group = (name, notes, target = `shell:AppsFolder\\${name}`) => ({ id: name, name, target, notes });
const LONG = "Cześć! Wysyłam plan na piątek: zaczynamy o dziewiątej, potem przegląd zgłoszeń, a po obiedzie próba nowej wersji na dwóch komputerach.\nDaj znać, czy pora pasuje, bo sala jest wolna tylko do piętnastej i trzeba ją zająć jeszcze dziś. Jeśli wolisz wtorek, też się da, ale wtedy bez projektora.";
const lists = [
  group("Rozmowy", [note(ago(0.2), "Ania", "Jesteś? Mam pytanie o jutro.", true), note(ago(12), "Ania", LONG, true), note(ago(95), "Zespół", "Bartek: gotowe, można sprawdzać"), note(on(22, 18, 20), "Bartek", "Dzięki!"), note(on(20, 9, 10), "Celina", "Zdjęcia z wyjazdu")]),
  group("Poczta", [note(ago(31), "Przegląd tygodnia", LONG, true)]),
  group("Kalendarz", [note(on(22, 8, 0), "Spotkanie za 15 minut", "Sala na parterze, 8:15"), note(on(3, 8, 0), "Urodziny Darka")]),
  group("Kopia zapasowa systemu i wszystkich dysków na tym komputerze", [note(on(30, 12, 0, 10, 2025), "")], null),
];
const viewOf = (groups, more = {}) => ({ access: "allowed", trouble: false, total: groups.reduce((all, { notes }) => all + notes.length, 0), groups, ...more });
const icon = (c) => "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="${c}"/><circle cx="16" cy="16" r="7" fill="#fff" fill-opacity=".85"/></svg>`);
const pages = [];

async function open(view, extra = {}, scheme = "dark") {
  const page = await look("theme.css", { current_popup: "notices", popup_corner: [900, 0], notices_state: view, icon: icon("#4a8fe0"), ...extra }, "notices", 400, 640, scheme);
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: still });
  await page.go(`http://127.0.0.1:${process.env.PREVIEW_PORT ?? 9555}/notices.html`, 300);
  await until(page, `getComputedStyle(document.body).opacity === "1" && calls.some(([n, a]) => n === "quick_fit" && a.height)`);
  page.key = async (key) => { for (const type of ["keyDown", "keyUp"]) await page.send("Input.dispatchKeyEvent", { type, key, code: key, ...(type === "keyDown" && key === "Enter" && { text: "\r" }), windowsVirtualKeyCode: { Enter: 13, Tab: 9, Escape: 27, Delete: 46, End: 35, Home: 36, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40 }[key] }); await sleep(30); };
  page.hover = async (what) => { const [x, y] = await page.run(`const b = document.querySelector(${JSON.stringify(what)}).getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]`); await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }); await sleep(250); };
  pages.push(page); return page;
}
async function until(page, what) {
  for (let i = 0; i < 100; i++) { if (await page.run(`return Boolean(${what})`)) return true; await sleep(50); }
  ok(`waiting for ${what}`, false, null); return false;
}
const settled = async (page) => { await until(page, `!document.querySelector(".leaving") && !document.getAnimations().some((a) => a.playState === "running" && !(a instanceof CSSTransition))`); await until(page, `calls.filter(([n, a]) => n === "quick_fit" && a.height).at(-1)[1].height === document.body.offsetHeight`); };
const read = (page) => page.run(`const $ = (s, n = document) => n.querySelector(s), shown = (n) => n && n.checkVisibility() ? n.innerText.trim() : null, b = document.body.getBoundingClientRect();
  return { count: shown($("#count")), clear: shown($("#clear")), groups: [...document.querySelectorAll(".group:not(.leaving)")].map((g) => $("h2", g).textContent.slice(0, 20) + ": " + [...g.querySelectorAll(".note:not(.leaving)")].map((n) => (n.classList.contains("fresh") ? "*" : "") + $("b", n).textContent + " (" + $("time", n).textContent + ")" + ($(".fold", n).checkVisibility() ? "+" : "")).join(", ") + (shown($(".more", g)) ? " | " + shown($(".more", g)) : "")),
    title: shown($("#state b")), text: shown($("#state p")), main: shown($("#main")), native: shown($("#native")), stale: shown($("#stale")), rest: shown($("#rest")), here: document.activeElement?.closest?.(".note")?.querySelector("b").textContent ?? document.activeElement?.className ?? null,
    top: Math.round(b.top), below: Math.round(innerHeight - b.bottom), height: Math.round(b.height), fit: calls.filter(([n, a]) => n === "quick_fit" && a.height).at(-1)?.[1].height,
    wide: [...document.querySelectorAll("#list, .group, .note, body > header")].some((n) => n.scrollWidth > n.clientWidth + 1), asked: calls.filter(([n]) => n === "notices_check").length, removed: calls.filter(([n]) => n === "notices_remove").map(([, a]) => a.ids) }`);

/* ---- the list ---- */
const FIRST = ["Rozmowy: *Ania (przed chwilą) | jeszcze 4", "Poczta: *Przegląd tygodnia (31 min temu)+", "Kalendarz: Spotkanie za 15 minut (wczoraj 08:00) | jeszcze 1", "Kopia zapasowa syste: Powiadomienie bez treści (30 lis 2025)"];
for (const [name, extra, scheme] of [["dark", {}, "dark"], ["light", {}, "light"], ["mac-dark", top, "dark"], ["mac-light", top, "light"]]) {
  const page = await open(viewOf(lists), extra, scheme), seen = await read(page);
  ok(`the list, ${name}`, seen.groups.join() === FIRST.join() && seen.count === "9" && seen.clear === "Wyczyść wszystko" && seen.title === null && seen.stale === null && seen.rest === null && !seen.wide && seen.fit === seen.height && seen.height <= 620 && (name.startsWith("mac") ? seen.top : seen.below) === 10 && seen.asked === 1, seen);
  await sleep(300); await page.shot(`notices-${name}`);
  await page.run(`document.querySelector(".more").click(); document.querySelectorAll(".group")[1].querySelector(".fold").click()`); await settled(page);
  const wide = await read(page);
  ok(`everything spread out, ${name}`, wide.groups[0] === "Rozmowy: *Ania (przed chwilą), *Ania (12 min temu)+, Zespół (16:55), Bartek (wczoraj 18:20), Celina (niedz. 09:10) | Pokaż mniej" && await page.run(`const n = document.querySelectorAll(".group")[1].querySelector("p"); return n.scrollHeight <= n.clientHeight + 1 && n.offsetHeight > 80`) && !wide.wide && wide.height === 620 - 0, wide);
  await page.hover(".note:nth-child(2)"); await page.shot(`notices-wide-${name}`);
  const over = await page.run(`const n = document.querySelector(".note:nth-child(2)"), o = (s) => Number(getComputedStyle(n.querySelector(s)).opacity); return [o(":scope > .cross"), o("time"), Number(getComputedStyle(document.querySelector(".note .cross")).opacity)]`);
  ok(`the cross takes the place of the time under the pointer, ${name}`, over.join() === "1,0,0", over);
}

/* ---- the mouse ---- */
{ const page = await open(viewOf(lists));
  await page.run(`window.first = document.querySelector(".note"); first.querySelector(":scope > .cross").click()`); let seen = await read(page);
  ok("taking one away shows the next at once", seen.groups[0] === "Rozmowy: *Ania (12 min temu)+ | jeszcze 3" && seen.count === "8" && seen.removed.join() === String(lists[0].notes[0].id) && await page.run(`return first.isConnected && first.inert`), seen);
  await page.run(`fire("notices", ${JSON.stringify(viewOf(lists))})`); seen = await read(page); ok("an answer from before that does not bring it back", seen.count === "8" && seen.groups[0].includes("jeszcze 3"), seen); await settled(page);
  await page.run(`document.querySelectorAll(".group > header .cross")[1].click()`); await settled(page); seen = await read(page);
  ok("a group goes away whole, and only it", seen.groups.length === 3 && seen.groups[1].startsWith("Kalendarz") && seen.removed.at(-1).join() === String(lists[1].notes[0].id), seen);
  await page.run(`document.querySelectorAll(".note")[1].click(); document.querySelectorAll(".note")[2].click()`); const opened = await page.run(`return calls.filter(([n]) => n === "notices_open").map(([, a]) => a.group)`);
  ok("a click opens the program, if there is one to open", opened.join() === "Kalendarz", opened);
  const names = await page.run(`return [...document.querySelectorAll("button")].filter((n) => n.checkVisibility()).map((n) => n.ariaLabel || n.innerText.trim())`); ok("every button has a name", names.every(Boolean), names);
  const shown = await page.run(`return Number(document.querySelector("#count").textContent)`); // folded ones too
  await page.run(`ahead = 1000; document.querySelector("#clear").click()`); await until(page, `document.querySelector("#state").checkVisibility()`); await settled(page); seen = await read(page);
  ok("clearing everything ends in peace", seen.title === "Nie ma nowych powiadomień" && !seen.groups.length && seen.clear === null && seen.count === null && seen.removed.length === 2 && (await page.run(`return calls.filter(([n]) => n === "notices_clear").map(([, a]) => a.ids.length)`)).join() === String(shown) && seen.main === null && seen.native === null && seen.height < 230, seen);
  await page.shot("notices-empty");
  await page.run(`ahead = 60000; fire("notices", ${JSON.stringify(viewOf([group("Poczta", [note(NOW + 60_000, "Nowy list", "Treść", true)])]))})`); await settled(page); seen = await read(page); ok("a new one comes to the empty list", seen.groups.join() === "Poczta: *Nowy list (przed chwilą)" && seen.title === null, seen);
  await page.run(`document.querySelector("#setup").click()`); ok("the gear leads to its settings", (await page.run(`return calls.filter(([n]) => n === "widget_settings").map(([, a]) => a.widget).join()`)) === "notices"); }

/* ---- the keyboard ---- */
{ const page = await open(viewOf(lists), top); const here = async () => (await read(page)).here, went = [];
  for (const key of ["ArrowDown", "ArrowDown", "ArrowDown", "ArrowUp", "ArrowUp"]) { await page.key(key); went.push(await here()); }
  ok("arrows go over the cards and what is under them", went.join() === "Ania,more,Przegląd tygodnia,more,Ania", went); await page.shot("notices-focus");
  await page.key("Delete"); let seen = await read(page); ok("Delete takes the card away and stays in its place", seen.removed.join() === String(lists[0].notes[0].id) && seen.here === "Ania" && seen.groups[0].startsWith("Rozmowy: *Ania (12 min"), seen);
  await page.key("ArrowRight"); const whole = await page.run(`return document.activeElement.classList.contains("whole")`); await page.key("ArrowLeft"); ok("the right arrow shows the whole text, the left one folds it", whole && !(await page.run(`return document.activeElement.classList.contains("whole")`)));
  await page.key("ArrowDown"); await page.key("Enter"); await settled(page); ok("Enter on “4 more” spreads the group", (await read(page)).groups[0].endsWith("Pokaż mniej"));
  await page.key("Home"); await page.key("ArrowDown"); await page.key("Delete"); seen = await read(page); ok("in a spread group the focus goes to the neighbour", seen.here === "Bartek" && seen.groups[0].split(", ").length === 3, seen);
  await page.key("End"); await page.key("Delete"); await settled(page); ok("after the last one it goes back", (await here()) === "more" || (await here()) === "Spotkanie za 15 minut", await here());
  await page.key("Home"); await page.key("Enter"); ok("Enter opens the program", (await page.run(`return calls.filter(([n]) => n === "notices_open").map(([, a]) => a.group).join()`)) === "Rozmowy");
  await page.key("Escape"); ok("Escape closes", await page.run(`return calls.some(([n]) => n === "close_popup")`)); }

/* ---- without a list ---- */
for (const [name, view, extra, scheme, expect] of [
  ["denied", { access: "denied" }, {}, "dark", (s) => s.title === "Windows nie pozwala czytać powiadomień" && s.main === "Otwórz ustawienia Windows" && s.native === "Powiadomienia Windows"],
  ["denied-light", { access: "denied" }, top, "light", (s) => s.main && s.native],
  ["unasked", { access: "unasked" }, {}, "light", (s) => s.main === "Zezwól" && s.native],
  ["silent", { trouble: true }, {}, "dark", (s) => s.title === "Windows nie odpowiada" && s.main === "Spróbuj ponownie" && s.native],
  ["checking", { access: "unknown" }, {}, "dark", (s) => s.title === "Sprawdzam…" && !s.main && !s.native],
  ["none", {}, top, "light", (s) => s.title === "Nie ma nowych powiadomień" && !s.main && !s.native],
]) {
  const page = await open(viewOf([], view), extra, scheme), seen = await read(page);
  ok(`without a list: ${name}`, expect(seen) && seen.clear === null && seen.count === null && !seen.groups.length && !seen.wide && seen.fit === seen.height && seen.height < 330, seen);
  await sleep(200); await page.shot(`notices-${name}`);
  if (seen.main) {
    await page.run(`document.querySelector("#main").click(); document.querySelector("#native").click()`); const sent = await page.run(`return calls.filter(([n]) => ["open_from_popup", "notices_allow", "notices_check", "system", "close_popup"].includes(n)).map(([n, a]) => [n, ...Object.values(a ?? {})].join(" "))`);
    const way = { denied: "open_from_popup ms-settings:privacy-notifications", unasked: "notices_allow", silent: "notices_check" }[name.split("-")[0]]; ok(`both ways out: ${name}`, sent.slice(1).join() === `${way},close_popup,system notifications`, sent);
  }
}

/* ---- the rest ---- */
{ const page = await open(viewOf(lists, { trouble: true, total: 239 }), {}, "light"), seen = await read(page); ok("an old list and a list that is too long say so", seen.stale?.includes("nieaktualna") && seen.rest?.includes("230") && seen.count === "239" && !seen.wide, seen); await page.shot("notices-stale");
  const evil = [group("<img src=x onerror=alert(1)>", [note(ago(3), "<b>gruby</b>", "<script>window.stolen = 1</script>\n<img src=x onerror='window.stolen = 1'>"), note(ago(4), "x".repeat(140), "y".repeat(800))])];
  await page.run(`fire("notices", ${JSON.stringify(viewOf(evil))})`); await settled(page); await page.run(`document.querySelector(".more").click()`); await settled(page);
  const safe = await page.run(`const n = document.querySelector(".note"); return [n.querySelector("b").textContent, n.querySelector("p").textContent.startsWith("<script>"), document.querySelectorAll(".note img, .note script, h2 img").length, window.stolen ?? 0, document.querySelector("#list").scrollWidth <= document.querySelector("#list").clientWidth]`);
  ok("what notifications say is only text, however long", safe.join() === "<b>gruby</b>,true,0,0,true", safe); await page.shot("notices-text"); }
{ const page = await open(viewOf(lists)), many = [group("Rozmowy", Array.from({ length: 200 }, (_, i) => note(ago(i), `Osoba ${i}`, LONG)))];
  await page.run(`fire("notices", ${JSON.stringify(viewOf(many))})`); await settled(page); const took = await page.run(`const t = performance.now(); document.querySelector(".more").click(); document.body.offsetHeight; return Math.round(performance.now() - t)`); await settled(page);
  ok("two hundred of them open quickly", took < 400 && (await page.run(`return document.querySelectorAll(".note").length`)) === 200, took);
  await page.calm(); await page.run(`document.querySelector("#clear").click()`); await sleep(60); const seen = await read(page); ok("with animations turned off they go at once", seen.title === "Nie ma nowych powiadomień" && !(await page.run(`return document.querySelectorAll(".note").length`)), seen); }
{ const page = await open(null), seen = await read(page); ok("without an answer the page stays calm", seen.clear === null && !seen.groups.length, seen); }

console.log(pages.flatMap((page) => page.log).filter((line) => !line.includes("favicon")));
if (bad) process.exitCode = 1;
end();
