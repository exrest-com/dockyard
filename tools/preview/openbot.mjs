// The OpenBot pop-up: agents and their next routines, what it says without them, the one button, both edges of the screen and both themes.
import { look, end, style, sleep } from "./preview.mjs";
import { agentOf, botOf, programs } from "./computer.mjs";
let bad = 0;
const ok = (what, right, seen) => { if (!right) bad++; console.log(right ? "ok  " : "BAD ", what, JSON.stringify(seen)); };
const top = { look: { style: style("macos"), docked: true, explorer: "columns" } };
const NOW = Math.floor(new Date(2026, 11, 23, 9, 15) / 1000), at = (day, hour, minute = 0) => new Date(2026, 11, day, hour, minute) / 1000;
/** Every page thinks it is Wednesday, 23 December 2026, a quarter past nine. The page can move it with `ahead`, in seconds. */
const still = `{ const Real = Date; window.ahead = 0; const now = () => (${NOW} + ahead) * 1000; window.Date = class extends Real { constructor(...a) { super(...(a.length ? a : [now()])); } static now() { return now(); } }; }`;
const crew = botOf({ scripts: true, agents: [
  agentOf("Bruno", ["Podsumowanie tygodnia", at(26, 16)]),
  agentOf("Ada", ["Sprawdzenie zgłoszeń", at(23, 14)], ["Poranny raport", at(23, 11, 20)], ["Porządki w plikach", false], ["Kopia notatek", false]),
  agentOf("Celina", ["Szukanie nowości", false]),
  agentOf("Darek"),
] });
const pages = [];

async function open(state, extra = {}, scheme = "dark") {
  const page = await look("theme.css", { current_popup: "openbot", popup_corner: [300, 0], openbot_state: state, install_state: programs(!state || state.installed ? {} : { openbot: { there: false } }), ...extra }, "openbot", 356, 580, scheme);
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: still });
  await page.go(`http://127.0.0.1:${process.env.PREVIEW_PORT ?? 9555}/openbot.html`, 300);
  await until(page, `getComputedStyle(document.body).opacity === "1" && calls.some(([n, a]) => n === "quick_fit" && a.height)`);
  pages.push(page); return page;
}
async function until(page, what) {
  for (let i = 0; i < 100; i++) { if (await page.run(`return Boolean(${what})`)) return true; await sleep(50); }
  ok(`waiting for ${what}`, false, null); return false;
}
const settled = (page) => until(page, `calls.filter(([n, a]) => n === "quick_fit" && a.height).at(-1)[1].height === document.body.offsetHeight`);
const read = (page) => page.run(`const seen = (n) => n && n.offsetWidth > 0 ? n.innerText.replaceAll("\\n", " ").trim() || null : null, $ = (s) => document.querySelector(s), b = document.body.getBoundingClientRect();
  const cut = [...document.querySelectorAll("body > header :is(b, small, #version), .agent :is(b, em, div span, time, small), #why :is(b, p), #main")].filter((n) => n.offsetWidth && n.scrollWidth > n.clientWidth + 1).map((n) => n.innerText);
  return { state: seen($("#state")), version: seen($("#version")), agents: [...document.querySelectorAll(".agent")].map((n) => [[n.querySelector("b").innerText, n.querySelector("em").innerText].filter(Boolean).join(": "), ...[...n.querySelectorAll("div")].map((d) => [...d.children].map((c) => c.innerText).filter(Boolean).join(" ") + (d.className ? " *" : "")), ...[...n.querySelectorAll("small")].map((s) => s.innerText)].filter(Boolean).join(" | ")), some: seen($("#some")), older: seen($("#older")), faces: document.querySelectorAll(".agent .bot-face svg").length, title: seen($("#why b")), text: seen($("#why p")), risk: seen($("#risk")), button: seen($("#main")), dot: getComputedStyle($("#sign"), "::after").content !== "none",
    top: Math.round(b.top), below: Math.round(innerHeight - b.bottom), height: Math.round(b.height), fit: calls.filter(([n, a]) => n === "quick_fit" && a.height).at(-1)?.[1].height, cut, asked: calls.filter(([n]) => n === "openbot_check").length }`);

/* ---- agents ---- */
for (const [name, extra, scheme] of [["dark", {}, "dark"], ["light", {}, "light"], ["mac-dark", top, "dark"], ["mac-light", top, "light"]]) {
  const page = await open(crew, extra, scheme), seen = await read(page);
  ok(`agents, ${name}`, seen.agents.join("; ") === "Ada | Poranny raport o 11:20 * | Sprawdzenie zgłoszeń o 14:00 | 2 wstrzymane zadania; Bruno | Podsumowanie tygodnia w sobotę o 16:00; Celina | 1 wstrzymane zadanie; Darek | Nie ma zaplanowanych zadań"
    && seen.state === "Działa, 4 agentów" && seen.version === "0.95.0" && seen.dot && seen.some?.includes("Lokalnymi skryptami") && seen.older?.includes("0.96.6") && seen.faces === 4 && seen.title === null && seen.risk === null && seen.button === "Otwórz OpenBota" && !seen.cut.length && seen.fit === seen.height && (name.startsWith("mac") ? seen.top : seen.below) === 10 && seen.asked === 1, seen);
  await sleep(600); await page.shot(`openbot-${name}`);
}

/* ---- what they are doing ---- */
const states = { Bruno: ["working", NOW - 65 * 60], Ada: ["ready", null], Celina: ["needsPerson", null], Darek: ["queued", null] };
const busy = { ...crew, version: "0.96.6", agents: crew.agents.map((agent) => ({ ...agent, status: states[agent.name][0], since: states[agent.name][1] })) };
for (const [name, extra, scheme] of [["dark", {}, "dark"], ["light", top, "light"]]) {
  const page = await open(busy, extra, scheme), seen = await read(page);
  ok(`what they are doing, ${name}`, seen.agents.map((one) => one.split(" | ")[0]).join("; ") === "Celina: czeka na Ciebie; Bruno: pracuje od 1 godz.; Darek: ma coś w kolejce; Ada" && seen.agents[3].includes("11:20 *") && seen.older === null && seen.some && !seen.cut.length && seen.fit === seen.height, seen);
  await sleep(600); await page.shot(`openbot-busy-${name}`);
}

/* ---- the picture in the corner: the icon of the installed OpenBot, taken by the program ---- */
{ const icon = "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><rect width="96" height="96" rx="22" fill="#7a9"/></svg>'), seen = `const sign = document.querySelector("#sign"), image = sign.querySelector("img"); return { image: image?.offsetWidth ?? 0, high: image?.offsetHeight ?? 0, robot: sign.querySelector("svg").checkVisibility(), asked: calls.filter(([n]) => n === "openbot_icon").length, dot: getComputedStyle(sign, "::after").content }`;
  const page = await open(crew, { openbot_icon: icon }); let s = await page.run(seen);
  ok("the icon of OpenBot stands in the corner", s.image === 42 && s.high === 42 && !s.robot && s.asked === 1 && s.dot !== "none", s); await sleep(600); await page.shot("openbot-icon");
  s = await page.run(`fire("openbot", ${JSON.stringify({ ...crew, installed: false, version: null, running: false, agents: null })}); await new Promise((r) => setTimeout(r, 60)); ${seen}`);
  ok("and without OpenBot here our own drawing is back", !s.image && s.robot && s.asked === 1, s); }

/* ---- without agents ---- */
for (const [name, state, extra, scheme, expect] of [
  ["missing", { installed: false, version: null, running: false }, {}, "dark", (s) => s.state === "Nie zainstalowany" && s.version === null && s.title && s.button === "Zobacz OpenBota na GitHubie" && !s.risk && !s.dot],
  ["closed", { running: false }, top, "light", (s) => s.state === "Wyłączony" && s.title === null && s.text && !s.risk && !s.dot],
  ["scripts-off", {}, {}, "dark", (s) => s.state === "Działa" && s.text.includes("Lokalne skrypty") && s.text.includes("Local scripts") && s.risk.includes("każdy program") && s.dot],
  ["scripts-off-light", {}, top, "light", (s) => s.risk.includes("Wybór należy do Ciebie")],
  ["nobody", { scripts: true, trouble: "notAllowed" }, {}, "light", (s) => s.risk && s.text.includes("Lokalne skrypty")],
  ["starting", { scripts: true, trouble: "closed" }, {}, "dark", (s) => s.text.startsWith("Może dopiero się uruchamia") && s.risk],
  ["no-node", { scripts: true, trouble: "noNode" }, {}, "dark", (s) => s.title.includes("Node.js") && !s.risk],
  ["silent", { scripts: true, trouble: "silent" }, {}, "light", (s) => s.title.includes("nie odpowiedział") && !s.risk],
  ["unclear", { scripts: true, trouble: "unclear" }, top, "dark", (s) => s.title.includes("Nie da się odczytać") && !s.risk],
  ["checking", { scripts: true }, {}, "dark", (s) => s.title === null && s.text === "Sprawdzam agentów…"],
]) {
  const page = await open(botOf(state), extra, scheme), seen = await read(page);
  ok(`without agents: ${name}`, expect(seen) && seen.some === null && !seen.agents.length && !seen.cut.length && seen.fit === seen.height && seen.height <= 560, seen);
  await sleep(300); await page.shot(`openbot-${name}`);
}

/* ---- OpenBot on a server ---- */
const afar = (...ways) => ways.map((status, i) => ({ ...agentOf(["Ada", "Bruno", "Celina"][i]), status }));
for (const [name, state, expect] of [
  ["server", { agents: afar("ready", "working") }, (s) => s.state === "Połączony z serwerem, 2 agentów" && s.agents.join() === "Bruno: pracuje,Ada: wolny" && s.title === null],
  ["server-away", { agents: afar(null, null), trouble: "away" }, (s) => s.state === "Serwer nie odpowiada, 2 agentów" && s.agents.length === 2 && s.title === "Serwer nie odpowiada"],
  ["server-refused", { trouble: "refused" }, (s) => s.state === "Brak dostępu" && s.title.includes("nie przyjmuje klucza") && !s.agents.length],
  ["server-unclear", { trouble: "unclear" }, (s) => s.state === "Niezrozumiała odpowiedź serwera" && s.text.includes("Tasks") && !s.agents.length],
  ["server-empty", { trouble: "notAllowed" }, (s) => s.title.includes("nie obejmuje") && !s.agents.length],
  ["server-first", {}, (s) => s.state === "Łączę z serwerem…" && s.text === "Łączę z serwerem…"],
]) {
  const page = await open(botOf({ installed: false, version: null, running: false, server: true, agents: null, ...state })), seen = await read(page);
  const more = await page.run(`const seen = (id) => document.getElementById(id).checkVisibility(); return { far: seen("far"), some: seen("some"), older: seen("older"), get: seen("get"), main: seen("main"), dot: document.body.classList.contains("running") }`);
  ok(`agents of a server: ${name}`, expect(seen) && more.far === Boolean(state.agents) && !more.some && !more.older && !more.get && !more.main && more.dot === (name === "server") && !seen.cut.length && seen.fit === seen.height, { ...seen, ...more });
  await sleep(300); await page.shot(`openbot-${name}`);
}

/* ---- the buttons ---- */
{ const page = await open(botOf()), seen = await page.run(`const n = document.querySelector("#setup"), [a, b] = [n, document.querySelector("#version")].map((x) => x.getBoundingClientRect()); n.click(); return [n.title, n.ariaLabel, a.width > 20 && a.right <= innerWidth - 8 && a.left >= b.right, calls.filter(([n]) => n === "widget_settings").map(([, a]) => a.widget).join()]`);
  ok("the gear leads to the settings of OpenBot", seen.join() === "Ustawienia widgetu,Ustawienia widgetu,true,openbot", seen); }
{ const page = await open(botOf({ installed: false, version: null, running: false })); await page.run(`document.querySelector("#get").click()`); const seen = await page.run(`return [document.querySelector("#get").textContent, document.querySelector("#terms").textContent.length > 20, calls.filter(([n]) => n === "install_start").map(([, a]) => a.id).join()]`);
  ok("a missing OpenBot can be installed", seen.join() === "Zainstaluj OpenBot,true,openbot", seen); }
{ const page = await open(botOf({ installed: false, version: null, running: false })), fire = (more) => page.run(`fire("install", ${JSON.stringify(programs({ openbot: { there: false, can: false, busy: true, stage: "waiting", share: null, done: null, all: null, ended: null, left: null, ...more } }))}); await new Promise((r) => setTimeout(r, 400)); const n = document.querySelector(".install"), g = document.querySelector("#get"); return [n.offsetWidth > 0 ? n.querySelector("p").innerText.trim() : "", n.querySelector("i").offsetWidth > 100, g.offsetWidth > 0 ? g.textContent : "", document.querySelector("#terms").offsetWidth > 0].join("; ")`);
  let seen = await fire({ stage: "downloading", share: 0.6, done: 71, all: 118 }); ok("downloading OpenBot shows how far it is", seen === "Pobieram: 71 z 118 MB; true; Instaluję…; false", seen); await page.shot("openbot-install-downloading");
  seen = await fire({ stage: "installing" }); ok("its installer may ask", seen.startsWith("Instaluję, to może potrwać minutę. Windows może zapytać o zgodę; true"), seen); await page.shot("openbot-install-installing");
  seen = await fire({ busy: false, stage: null, trouble: "Instalacja została przerwana." }); ok("a failure can be tried again", seen === "Instalacja została przerwana.; false; Spróbuj ponownie; false", seen); await page.shot("openbot-install-failed");
  seen = await fire({ busy: false, stage: null, there: true, ended: { what: "installed", version: "0.96.6" }, left: 60000 }); await page.run(`fire("openbot", ${JSON.stringify(botOf({ running: false, version: "0.96.6" }))})`); await settled(page); ok("once installed it says so above the button that opens it", seen === "Zainstalowano, wersja 0.96.6; false; ; false" && (await read(page)).button === "Otwórz OpenBota", seen); await sleep(300); await page.shot("openbot-install-done"); }
for (const [state, name, sent] of [[botOf({ running: false }), "openbot_open", undefined], [botOf({ installed: false, version: null, running: false }), "open_from_popup", "https://github.com/openbot-hub/openbot"]]) {
  const page = await open(state); await page.run(`document.querySelector("#main").click()`);
  const calls = await page.run(`return calls.filter(([n]) => n.includes("open_from") || n === "openbot_open").map(([n, a]) => [n, a?.target])`);
  ok(`the button: ${name}`, calls.length === 1 && calls[0][0] === name && (calls[0][1] ?? undefined) === sent, calls);
}

/* ---- while it is open ---- */
const C = await open(null); ok("nothing known yet, nothing claimed", (await read(C)).button === null && (await read(C)).state === null, await read(C));
await C.run(`fire("openbot", ${JSON.stringify(crew)})`); await settled(C); const before = await read(C); ok("the list comes in", before.agents.length === 4 && before.fit === before.height, before.height);
await C.run(`window.ahead = 3 * 3600; fire("openbot", ${JSON.stringify(crew)})`); const passed = await read(C); ok("a time that has passed is not shown", passed.agents[0] === "Ada | Sprawdzenie zgłoszeń o 14:00 * | Poranny raport | 2 wstrzymane zadania", passed.agents[0]);
const unsure = { ...crew, agents: crew.agents.map((agent) => (agent.name === "Bruno" ? { ...agent, unsure: true, routines: agent.routines.map((one) => ({ ...one, next: null })) } : agent)) };
await C.run(`window.ahead = 0; fire("openbot", ${JSON.stringify(unsure)})`); const halfway = await read(C); ok("times that could not be checked are not passed over in silence", halfway.agents.some((one) => one.startsWith("Bruno") && one.includes("Nie udało się sprawdzić godzin")) && !halfway.agents.join().includes("*"), halfway.agents);
await C.run(`fire("openbot", ${JSON.stringify({ ...crew, trouble: "silent" })})`); const kept = await read(C); ok("without an answer the last list stays, with a note", kept.agents.length === 4 && kept.title.includes("nie odpowiedział"), kept.title);
await C.run(`fire("openbot", ${JSON.stringify(botOf({ running: false }))})`); await settled(C); const closed = await read(C); ok("closing takes the agents away", !closed.agents.length && closed.state === "Wyłączony" && !closed.dot && closed.fit === closed.height, closed);
const long = Array.from({ length: 12 }, (_, i) => agentOf(`Agent o bardzo długiej nazwie, która się nie zmieści, numer ${i}`, ["Zadanie o równie długiej nazwie, które też się nie mieści", at(28, i)], [null, null]));
await C.run(`window.ahead = 0; fire("openbot", ${JSON.stringify(botOf({ scripts: true, agents: [{ id: "x", name: null, routines: [] }, ...long] }))})`); await settled(C); await sleep(600);
const full = await read(C); ok("many agents stay inside the window and scroll", full.agents.length === 13 && full.height <= 560 && full.agents.at(-1).startsWith("Agent bez nazwy") && full.agents[0].includes("Zadanie bez nazwy") && await C.run(`const f = document.querySelector("footer").getBoundingClientRect(), l = document.querySelector("#list"); return f.bottom <= innerHeight && l.scrollHeight > l.clientHeight && l.scrollWidth <= l.clientWidth`), { height: full.height });
await C.shot("openbot-many"); await C.run(`dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }))`); ok("Escape closes it", await C.run(`return calls.some(([n]) => n === "close_popup")`));

console.log(pages.flatMap(({ log }) => log).filter((line) => !line.includes("favicon")));
if (bad) process.exitCode = 1;
end();
