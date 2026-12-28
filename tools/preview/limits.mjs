// The pop-up with the limits of every account: numbers, what it says without them, checking again, both edges of the screen and both themes.
import { look, end, style, sleep } from "./preview.mjs";
import { limitsOf, programs, usageOf } from "./computer.mjs";
let bad = 0;
const ok = (what, right, seen) => { if (!right) bad++; console.log(right ? "ok  " : "BAD ", what, JSON.stringify(seen)); };
const top = { look: { style: style("macos"), docked: true, explorer: "columns" } };
const NOW = Math.floor(new Date(2026, 11, 23, 9, 15) / 1000), at = (day, hour, minute = 0) => new Date(2026, 11, day, hour, minute) / 1000;
/** Every page thinks it is Wednesday, 23 December 2026, a quarter past nine. The page can move it with `ahead`, in seconds. */
const still = `{ const Real = Date; window.ahead = 0; const now = () => (${NOW} + ahead) * 1000; window.Date = class extends Real { constructor(...a) { super(...(a.length ? a : [now()])); } static now() { return now(); } }; }`;
const usage = (session, week, more = {}) => usageOf({ used: session, resets: at(23, 11, 20) }, { used: week, resets: at(26, 4) }, { plan: "Max", ...more });
/** One Claude account with these fields and two programs that are not here. */
const view = (more = {}, others = [{ id: "codex", trouble: "missing" }, { id: "gemini", trouble: "missing" }]) => limitsOf([{ id: "claude", who: "ania@example.com", ...more }, ...others]);
const pages = [];

async function open(state, extra = {}, scheme = "dark") {
  const page = await look("theme.css", { current_popup: "limits", popup_corner: [300, 0], limits_state: state, install_state: programs(Object.fromEntries(state.sources.filter((one) => one.trouble === "missing").map((one) => [one.kind, { there: false, can: false }]))), ...extra }, "limits", 356, 580, scheme);
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: still });
  await page.go(`http://127.0.0.1:${process.env.PREVIEW_PORT ?? 9555}/limits.html`, 300);
  await until(page, `getComputedStyle(document.body).opacity === "1" && calls.some(([n, a]) => n === "quick_fit" && a.height)`);
  pages.push(page); return page;
}
async function until(page, what) {
  for (let i = 0; i < 100; i++) { if (await page.run(`return Boolean(${what})`)) return true; await sleep(50); }
  ok(`waiting for ${what}`, false, null); return false;
}
const read = (page) => page.run(`const seen = (n) => n && n.offsetWidth > 0 ? n.innerText.replaceAll("\\n", " ").trim() : null, $ = (s) => document.querySelector(s), b = document.body.getBoundingClientRect(), all = [...document.querySelectorAll(".limit")];
  const cut = [...document.querySelectorAll("header b, .limit :is(b, span), #empty :is(b, p, button), .source > p, #seen, #check")].filter((n) => n.offsetWidth && n.scrollWidth > n.clientWidth + 1).map((n) => n.innerText);
  return { rows: all.map((n) => ["b", "strong", "small"].map((s) => n.querySelector(s).innerText).concat(n.classList.contains("hot") ? "hot" : n.classList.contains("warm") ? "warm" : "").join(" | ")), plan: seen($(".plan")), who: [...document.querySelectorAll(".source")].map((n) => ["b", "small"].map((s) => n.querySelector("header " + s).innerText).join(" ")).join("; "), button: seen($(".source > button")), empty: seen($("#empty b")), text: seen($("#empty p")), get: seen($("#get")), trouble: seen($(".source > p")), when: seen($("#seen")), check: $("#check").disabled ? "off" : $("#check").title,
    top: Math.round(b.top), below: Math.round(innerHeight - b.bottom), height: Math.round(b.height), fit: calls.filter(([n, a]) => n === "quick_fit" && a.height).at(-1)?.[1].height, cut, asked: calls.filter(([n]) => n === "limits_check").map(([, a]) => a.now) }`);

/* ---- numbers ---- */
for (const [name, extra, scheme] of [["dark", {}, "dark"], ["light", {}, "light"], ["mac-dark", top, "dark"], ["mac-light", top, "light"]]) {
  const page = await open(view({ usage: usage(41, 78, { models: [{ name: "Fable", used: 96, resets: at(26, 4) }] }), seen: NOW - 20 }), extra, scheme), seen = await read(page);
  ok(`numbers, ${name}`, seen.rows.join("; ") === "5 godzin | 59% | Odnowi się o 11:20, za 2 godz. 5 min | ; Tydzień | 22% | Odnowi się w sobotę o 4:00 | warm; Tydzień, tylko Fable | 4% | Odnowi się w sobotę o 4:00 | hot"
    && seen.plan === "Max" && seen.empty === null && seen.trouble === null && seen.when === "Sprawdzono przed chwilą" && !seen.cut.length && seen.fit === seen.height && (name.startsWith("mac") ? seen.top : seen.below) === 10 && seen.asked.join() === "false", seen);
  await sleep(600); await page.shot(`limits-${name}`);
}

/* ---- when it renews ---- */
const W = await open(view({ usage: usage(0, 9), seen: at(23, 9, 2) }));
for (const [resets, used, text] of [
  [at(23, 9, 15) + 30, 5, "Odnowi się o 9:15, za chwilę"], [at(23, 9, 55), 5, "Odnowi się o 9:55, za 40 min"], [at(23, 12, 15), 5, "Odnowi się o 12:15, za 3 godz."],
  [at(24, 4), 5, "Odnowi się jutro o 4:00, za 18 godz. 45 min"], [at(24, 12), 5, "Odnowi się jutro o 12:00"], [at(29, 7), 5, "Odnowi się we wtorek o 7:00"],
  [at(30, 7), 5, "Odnowi się w środę, 30 grudnia o 7:00"], [at(35, 7), 5, "Odnowi się 4 stycznia o 7:00"], [at(23, 9), 97, "Limit odnowił się o 9:00"], [null, 0, "Jeszcze nic nie poszło"], [null, 3, "Nie wiadomo, kiedy się odnowi"],
]) {
  await W.run(`fire("limits", ${JSON.stringify(view({ usage: usage(1, 9, { session: { used, resets } }), seen: at(23, 9, 2) }))})`);
  const [row] = (await read(W)).rows, percent = resets && resets < NOW ? "–" : `${100 - used}%`;
  ok(text, row.startsWith(`5 godzin | ${percent} | ${text} | `), row);
}
await W.run(`fire("limits", ${JSON.stringify(view({ usage: usage(1, 9, { session: null, plan: null }), seen: at(23, 9, 2) }))})`);
const missing = await read(W); ok("a limit that did not come is not a zero", missing.rows[0] === "5 godzin | – | Program nie podaje tego limitu | " && missing.plan === null && missing.when === "Sprawdzono o 9:02", missing);
await W.shot("limits-part");

/* ---- several accounts ---- */
const several = limitsOf([
  { id: "claude", who: "ania@example.com", usage: usage(41, 78), seen: NOW - 20 }, { id: "claude-1", who: "praca@example.com", usage: usage(12, 9, { plan: "Team" }), seen: NOW - 900 },
  { id: "codex", who: "ania@example.com", usage: usage(2, 0, { plan: "Free", session: null, days: 30, week: { used: 6, resets: at(26, 4) }, models: [{ name: "Mini", used: 3, resets: at(26, 4) }] }), seen: NOW }, { id: "gemini", trouble: "signedOut" }]);
for (const [name, extra, scheme] of [["dark", {}, "dark"], ["mac-light", top, "light"]]) {
  const page = await open(several, extra, scheme), seen = await read(page);
  ok(`several accounts, ${name}`, seen.who === "Claude ania@example.com; Claude praca@example.com; Codex ania@example.com; Gemini Antigravity CLI" && seen.rows.length === 6 && seen.rows[4].startsWith("30 dni | 94%") && seen.rows[5].startsWith("Mini | 97%") && seen.when === "Sprawdzono o 9:00" && seen.fit === seen.height && seen.below >= 10 && !seen.cut.length, seen);
  await sleep(600); await page.shot(`limits-many-${name}`); await page.run(`document.querySelector("#list").scrollTop = 9999`); await page.shot(`limits-many-${name}-end`);
  if (scheme === "dark") { await page.run(`document.querySelector("#setup").click()`); const led = await page.run(`return calls.filter(([n]) => n === "widget_settings").map(([, a]) => a.widget).join()`); ok("the gear leads to the settings of the limits", led === "limits", led); }
}

/* ---- one account ---- */
{
  const page = await open({ ...several, about: "codex" }), seen = await read(page);
  ok("opened from one account, it is only about it", seen.who === "Codex ania@example.com" && seen.rows.length === 2 && seen.fit === seen.height, seen); await page.shot("limits-one");
  await page.run(`fire("limits", ${JSON.stringify({ ...several, about: "claude-1" })}); fire("open")`); await sleep(300); const next = await read(page); ok("another account takes its place", next.who === "Claude praca@example.com" && next.fit === next.height, next);
  await page.run(`fire("limits", ${JSON.stringify({ ...several, about: "claude-7" })})`); ok("an account that is gone does not leave it empty", (await read(page)).who.split("; ").length === 4);
  await page.run(`fire("limits", ${JSON.stringify({ ...several, sources: several.sources.map((one) => (one.id === "codex" ? { ...one, usage: null, trouble: "missing" } : one)), about: "codex" })}); fire("install", ${JSON.stringify(programs({ codex: { there: false, can: false } }))})`); const none = await read(page); ok("the button names the program of this account", none.empty?.includes("Codex") && none.get === "Zainstaluj Codex", none);
}

{ // the button stands by the first of the accounts on the screen that needs it, and tells the program why
  const page = await open({ ...several, sources: several.sources.map((one) => (one.id === "claude-1" ? { ...one, usage: null, trouble: "unclear" } : one)) });
  const where = await page.run(`const all = [...document.querySelectorAll(".source")].filter((n) => n.lastElementChild.offsetWidth); all[0]?.lastElementChild.click(); return [all.map((n) => n.querySelector("small").textContent).join(), calls.filter(([n]) => n === "install_start").map(([, a]) => [a.id, a.stale].join(" ")).join()]`);
  ok("the button stands by the account that needs it", where.join("; ") === "praca@example.com; claude true", where);
  await page.run(`fire("install", ${JSON.stringify(programs({ claude: { newer: "9.0" } }))})`); const once = await page.run(`return [...document.querySelectorAll(".source")].filter((n) => n.lastElementChild.offsetWidth).map((n) => n.querySelector("small").textContent).join()`);
  ok("one program has one button", once === "ania@example.com", once);
}

/* ---- without numbers ---- */
for (const [trouble, title] of [["signedOut", "Claude Code czeka na logowanie"], ["noLimits", "To konto nie ma limitów"], ["offline", "Brak połączenia"], ["silent", "Claude Code nie odpowiada"], ["unclear", "Nie da się odczytać limitów"]]) {
  const page = await open(view({ trouble }), ["signedOut", "unclear"].includes(trouble) ? top : {}, trouble === "noLimits" ? "light" : "dark"), seen = await read(page);
  ok(`without numbers: ${trouble}`, seen.trouble?.startsWith(`${title}. `) && seen.empty === null && !seen.rows.length && seen.check === "Odśwież" && !seen.cut.length && seen.height < 300 && seen.button === (trouble === "unclear" ? "Zaktualizuj Claude Code" : null) && seen.fit === seen.height, seen);
  await page.shot(`limits-${trouble}`);
}
{
  const page = await open(view({ trouble: "missing", who: null })), seen = await read(page);
  ok("no program at all", seen.empty === "Brak programu Claude Code" && seen.text.length > 20 && seen.get === "Zainstaluj Claude Code" && !seen.who && seen.fit === seen.height, seen); await page.shot("limits-missing");
  await page.run(`document.querySelector("#get").click()`); const sent = await page.run(`return calls.filter(([n]) => n === "install_start").map(([, a]) => a.id).join()`); ok("the button installs Claude Code", sent === "claude", sent);
  await page.run(`fire("install", ${JSON.stringify(programs({ claude: { there: false, can: false, busy: true } }))})`); const busy = await page.run(`const n = document.querySelector("#get"); return [n.textContent, n.disabled, n.offsetWidth > 0]`); ok("it says that it is installing", busy.join() === "Instaluję… Claude Code,true,true" || busy.join() === "Instaluję…,true,true", busy);
  await page.run(`fire("install", ${JSON.stringify(programs({ claude: { there: false, can: false, trouble: "Nie ma internetu." } }))})`); const failed = await page.run(`const n = document.querySelector("#get"); return [n.disabled, n.textContent, document.querySelector("#empty .install p").innerText.trim(), document.querySelector("#terms").offsetWidth]`); ok("a failed installation says why and can be tried again", failed.join() === "false,Spróbuj ponownie,Nie ma internetu.,0", failed);
}

/* ---- installing, step by step ---- */
const going = (page, where = "#empty") => page.run(`await new Promise((r) => setTimeout(r, 60)); const n = [...document.querySelectorAll("${where} .install")].find((one) => one.offsetWidth); if (!n) return null; const i = n.querySelector("i"), get = [...document.querySelectorAll("${where} button")].find((one) => one.offsetWidth);
  return { text: n.querySelector("p").innerText.trim(), bar: i.offsetWidth > 100, now: i.ariaValueNow, wide: Math.round(new DOMMatrix(getComputedStyle(i, "::before").transform).a * 100), moves: i.getAnimations({ subtree: true }).some((one) => one.animationName === "install-way"), aloud: n.querySelector("[role=status]").textContent, button: get ? [get.textContent, get.disabled].join() : null, state: n.dataset.state }`);
const step = (kind, more) => `fire("install", ${JSON.stringify(programs({ [kind]: { there: false, can: false, busy: true, stage: "waiting", share: null, done: null, all: null, ended: null, left: null, ...more } }))})`;
for (const [name, scheme, extra] of [["dark", "dark", {}], ["light", "light", top]]) {
  const page = await open(view({ trouble: "missing", who: null }), extra, scheme);
  await page.run(`window.watched = []; new MutationObserver(() => { const now = document.querySelector("#empty [role=status].aloud").textContent; if (watched.at(-1) !== now) watched.push(now); }).observe(document.querySelector("#empty"), { subtree: true, childList: true, characterData: true })`);
  for (const [shot, more, text, now] of [
    ["waiting", {}, "Przygotowuję…", null], ["unknown", { stage: "downloading" }, "Pobieram…", null], ["size", { stage: "downloading", done: 12 }, "Pobieram: 12 MB", null], ["downloading", { stage: "downloading", share: 0.25, done: 12, all: 48 }, "Pobieram: 12 z 48 MB", "25"],
    ["half", { stage: "downloading", share: 0.5, done: 1.3, all: 2.6 }, "Pobieram: 1,3 z 2,6 MB", "50"], ["checking", { stage: "checking" }, "Sprawdzam pobrany plik…", null], ["installing", { stage: "installing" }, "Instaluję, to może potrwać minutę", null], ["finishing", { stage: "finishing" }, "Kończę…", null],
  ]) {
    await page.run(step("claude", more)); await sleep(now ? 380 : 120); const seen = await going(page);
    ok(`${shot}, ${name}`, seen.text === text && seen.bar && seen.now === now && seen.moves === !now && (!now || seen.wide === Number(now)) && seen.button === "Instaluję…,true", seen);
    if (["waiting", "downloading", "checking", "installing", "finishing"].includes(shot)) await page.shot(`limits-install-${shot}-${name}`);
  }
  const heard = await page.run(`return watched.join("; ")`); ok("a screen reader hears every stage once, without numbers", heard === "Przygotowuję; Pobieram; Sprawdzam pobrany plik; Instaluję, to może potrwać minutę; Kończę", heard);
  await page.run(step("claude", { stage: "installing", trouble: "Trwa to dłużej niż zwykle. Instalacja działa dalej w tle." })); const slow = await going(page); ok("a slow installation says so and goes on", slow.text.startsWith("Trwa to dłużej") && slow.bar && slow.state === "busy", slow);
  await page.run(step("claude", { busy: false, stage: null, trouble: "Nie udało się pobrać programu. Sprawdź internet i spróbuj jeszcze raz." })); const failed = await going(page);
  ok(`failed, ${name}`, failed.text.startsWith("Nie udało się pobrać") && !failed.bar && failed.button === "Spróbuj ponownie,false" && failed.aloud === failed.text, failed); await sleep(300); await page.shot(`limits-install-failed-${name}`);
  await page.run(`document.querySelector("#get").click(); ${step("claude", { busy: false, there: true, can: true, stage: null, ended: { what: "installed", version: "2.1.356" }, left: 1500 })}`); const done = await going(page);
  ok(`done, ${name}`, done.text === "Zainstalowano, wersja 2.1.356" && !done.bar && done.button === null && done.state === "done", done); await sleep(500); await page.shot(`limits-install-done-${name}`);
  await page.run(`fire("limits", ${JSON.stringify(view({ usage: usage(41, 9), seen: NOW }))})`); const kept = await going(page, "#list"); ok("it stays when the numbers come", kept?.text === "Zainstalowano, wersja 2.1.356", kept); await sleep(300); await page.shot(`limits-install-numbers-${name}`);
  await sleep(1300); ok("and goes away after a while", (await going(page, "#list")) === null, await going(page, "#list"));
}
{ // one program, two accounts
  const page = await open({ ...several, sources: several.sources.map((one) => (one.id === "claude-1" ? { ...one, usage: null, trouble: "unclear" } : one)) });
  await page.run(`window.draws = 0; new MutationObserver(() => draws++).observe(document.querySelector(".source header"), { subtree: true, childList: true, characterData: true, attributes: true })`);
  const at = `[...document.querySelectorAll(".source .install")].filter((n) => n.offsetWidth).map((n) => n.parentElement.querySelector("small").textContent + ": " + n.querySelector("p").innerText.trim()).join()`;
  const fresh = { there: true, can: true, newer: "9.0" };
  await page.run(step("claude", { ...fresh, stage: "downloading", share: 0.1, done: 23, all: 231 })); const first = await page.run(`const before = draws; for (let i = 24; i < 60; i++) fire("install", ${JSON.stringify(programs({ claude: { ...fresh, busy: true, stage: "downloading", share: 0.2, all: 231, ended: null } }))}.map((one) => (one.busy ? { ...one, done: i } : one))); await new Promise((r) => setTimeout(r, 50)); return [${at}, draws - before]`);
  ok("the progress stands once, and numbers alone do not draw the page again", first.join("; ") === "ania@example.com: Pobieram: 59 z 231 MB; 0", first); await sleep(300); await page.shot("limits-install-update");
  await page.run(step("claude", { ...fresh, stage: "installing" })); ok("an update says that it is one", (await page.run(`return ${at}`)).endsWith("Aktualizuję, to może potrwać minutę"), await page.run(`return ${at}`));
  await page.run(step("claude", { ...fresh, newer: null, busy: false, stage: null, ended: { what: "updated", version: "9.0" }, left: 60000 })); ok("after an update one card says so", (await page.run(`return ${at}`)) === "ania@example.com: Zaktualizowano, wersja 9.0", await page.run(`return ${at}`));
  await page.run(step("codex", { stage: "installing" })); await page.run(`fire("limits", ${JSON.stringify(limitsOf([{ id: "codex", trouble: "missing" }]))})`); const asks = await going(page, "#empty"); ok("it says that Windows may ask", asks?.text === "Instaluję, to może potrwać minutę. Windows może zapytać o zgodę", asks); await page.shot("limits-install-asks");
  await page.calm(); await sleep(80); ok("without animations the bar is still there", await page.run(`const n = document.querySelector("#empty .install i"), s = getComputedStyle(n, "::before"); return n.offsetWidth > 100 && s.transform === "none" && Number(s.opacity) < 1`)); await page.shot("limits-install-calm");
}

/* ---- checking ---- */
const C = await open(view({ busy: true })); const first = await read(C);
ok("the first check says that it is going on", first.trouble === "Sprawdzam limity…" && first.check === "off" && first.when === "Sprawdzam…", first); await C.shot("limits-first");
await C.run(`fire("limits", ${JSON.stringify(view({ usage: usage(41, 9), seen: NOW }))})`); await until(C, `calls.filter(([n, a]) => n === "quick_fit" && a.height).at(-1)[1].height === document.body.offsetHeight && document.querySelector(".limit")`);
const after = await read(C); ok("numbers replace it", after.rows.length === 2 && after.trouble === null && after.check === "Odśwież" && after.fit === after.height, after);
await C.run(`document.querySelector("#check").click()`); ok("the button asks for a check now", (await read(C)).asked.join() === "false,true", (await read(C)).asked);
await C.run(`fire("limits", ${JSON.stringify(view({ usage: usage(41, 9), seen: NOW - 900, trouble: "offline" }))})`);
const old = await read(C); ok("without a connection the last numbers stay, with a note", old.rows.length === 2 && old.trouble.startsWith("Brak połączenia.") && old.when === "Sprawdzono o 9:00" && !old.cut.length, old); await C.shot("limits-old");
await C.run(`window.ahead = 3 * 3600; fire("limits", ${JSON.stringify(view({ usage: usage(41, 9), seen: NOW }))})`); const passed = await read(C);
ok("a number from before the renewal is not shown", passed.rows[0].startsWith("5 godzin | – | Limit odnowił się o 11:20"), passed.rows);
await C.run(`dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }))`); ok("Escape closes it", await C.run(`return calls.some(([n]) => n === "close_popup")`));
const many = Array.from({ length: 6 }, (_, i) => ({ name: `Bardzo długa nazwa modelu numer ${i} i jeszcze trochę`, used: i * 20, resets: at(26, 4) }));
await C.run(`window.ahead = 0; fire("limits", ${JSON.stringify(view({ usage: usage(41, 9, { models: many }), seen: NOW }))})`); await sleep(600);
const full = await read(C); ok("many limits stay inside the window", full.rows.length === 8 && full.height <= 560 && await C.run(`const f = document.body.getBoundingClientRect(), h = document.querySelector("#check").getBoundingClientRect(), g = document.querySelector("#setup").getBoundingClientRect(); return f.bottom <= innerHeight && h.right <= g.left + 1 && Math.abs(h.top - g.top) < 1`), { height: full.height }); await C.shot("limits-many");

console.log(pages.flatMap(({ log }) => log).filter((line) => !line.includes("favicon")));
if (bad) process.exitCode = 1;
end();
