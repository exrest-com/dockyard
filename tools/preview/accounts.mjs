// The accounts with limits in Dockyard Center (ui/center-accounts.js) on a page of their own: the list, the switches, removing an account
// and every step of adding one, with late answers, refusals and two sign-ins at once. Nobody signs in to anything: the program is made up.
import { end, look } from "./preview.mjs"; import { all, answers, limitsOf, programs, usageOf } from "./computer.mjs";
const ok = (name, good, extra = "") => { console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(extra)); if (!good) process.exitCode = 1; };
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const logs = [];
const numbers = usageOf({ used: 41, resets: null }, { used: 9, resets: null });
const SOURCES = [{ id: "claude", who: "ania@example.com", usage: numbers }, { id: "claude-1", who: "praca@example.com", usage: numbers, on: true }, { id: "codex", who: "ania@example.com", usage: numbers }, { id: "gemini", trouble: "missing" }];

/** What src/accounts.rs and src/limits.rs do: a page asks, a person clicks, and the news comes as events. `late` holds an answer back, `refuse` turns a command down. */
function pretend() {
  const plain = __TAURI__.core.invoke, rest = (ms) => new Promise((done) => setTimeout(done, ms));
  const rig = (window.rig = { turn: 0, courses: {}, view: null, late: {}, refuse: {} });
  const step = (more) => ({ on: false, leaving: false, link: null, code: null, trouble: null, added: null, ...more });
  const view = () => structuredClone({ turn: (rig.turn += 1), courses: rig.courses });
  rig.tell = () => fire("accounts", view());
  rig.set = (kind, more) => { if (more) rig.courses[kind] = step(more); else delete rig.courses[kind]; rig.tell(); };
  rig.limits = () => fire("limits", structuredClone(rig.view));
  const does = {
    limits_state: () => structuredClone(rig.view),
    limits_show: ({ id, on }) => { rig.view.sources.find((one) => one.id === id).on = on; rig.limits(); },
    accounts_state: view,
    accounts_add: ({ kind }) => { if (rig.courses[kind]?.on) throw "Logowanie już trwa. Dokończ je w przeglądarce albo anuluj."; rig.set(kind, { on: true }); },
    accounts_cancel: ({ kind }) => { if (rig.courses[kind]?.on) rig.set(kind, { ...rig.courses[kind], leaving: true }); else rig.set(kind); },
    accounts_open: () => {},
    accounts_forget: ({ id }) => { rig.view.sources = rig.view.sources.filter((one) => one.id !== id); rig.limits(); },
  };
  __TAURI__.core.invoke = async (name, args) => {
    if (!does[name]) return plain(name, args);
    calls.push([name, args]);
    const early = name === "accounts_state" && rig.late[name] ? view() : null; // read before the wait, so it is old when it comes
    if (rig.late[name]) await rest(rig.late[name]);
    if (rig.refuse[name]) throw rig.refuse[name];
    return early ?? does[name](args ?? {});
  };
  window.copied = [];
  Object.defineProperty(navigator, "clipboard", { value: { writeText: async (text) => { if (rig.noClipboard) throw new Error("no"); copied.push(text); } } });
}

/** The building blocks are the ones of ui/center.js. */
const SETUP = `
  document.head.innerHTML = ["theme", "popup", "limits-ring", "center", "center-tabs", "install", "center-accounts"].map((name) => '<link rel="stylesheet" href="/' + name + '.css">').join("");
  document.body.outerHTML = '<body class="glass"><main><div id="page"><div class="page"><div class="tab-page"></div></div></div><p id="said"></p></main></body>'; document.body.style.opacity = 1;
  const { el, paintGlass, listen } = await import("/common.js"); paintGlass({ width: innerWidth, height: innerHeight });
  let switches = 0;
  const row = (name, about, icon, control) => { const flips = control?.type === "checkbox", box = el(!control ? "button" : flips ? "label" : "div", "card"), text = el("span"); box.innerHTML = '<svg viewBox="0 0 20 20" aria-hidden="true">' + icon + "</svg>"; text.append(el("b", "", { textContent: name }), el("small", "", { textContent: about })); box.append(text, ...(control ? [control] : [])); if (flips) box.htmlFor = control.id = "switch-" + (switches += 1); return box; };
  const option = (name) => { const input = el("input", "", { type: "checkbox", ariaLabel: name, disabled: true }); input.setAttribute("role", "switch"); return input; };
  window.said = [];
  const install = (await import("/install.js")).createInstall(() => window.accounts?.dress());
  window.accounts = (await import("/center-accounts.js")).createAccounts({ row, option, install, say: (text) => said.push(text) });
  const group = el("section", "group"); group.append(el("h2", "", { textContent: "Konta" }), accounts.node); document.querySelector(".tab-page").append(group);
  listen("limits", ({ payload }) => accounts.show(payload));
  await Promise.all([...document.querySelectorAll("link")].map((link) => link.sheet || new Promise((r) => (link.onload = r))));
  await Promise.all([install.ask(), accounts.ask(), __TAURI__.core.invoke("limits_state").then(accounts.show)]); await new Promise((r) => setTimeout(r, 200));`;
const TOOLS = `const $ = (what) => document.querySelector(what), rest = (ms = 60) => new Promise((r) => setTimeout(r, ms)), sent = (name) => calls.filter(([one]) => one === name).map(([, args]) => args);
  const rows = () => [...document.querySelector(".accounts > .panel").children], line = (n) => [n.querySelector("b").textContent, n.querySelector("small").textContent];
  const course = (kind) => { const n = $('.course[data-kind="' + kind + '"]'); return n.hidden ? null : [...line(n), n.querySelector(".account-code").checkVisibility() ? n.querySelector(".account-code").textContent : "", ...[...n.querySelectorAll(".quiet")].filter((b) => b.checkVisibility()).map((b) => b.textContent)]; };
  const plus = (name) => [...document.querySelectorAll(".accounts > .panel:nth-of-type(2) > :first-child .quiet")].find((b) => b.textContent === name), tool = (kind, name) => [...document.querySelectorAll('.course[data-kind="' + kind + '"] .quiet')].find((b) => b.checkVisibility() && b.textContent === name);
  const here = () => { const n = document.activeElement; return n === document.body ? "" : n.ariaLabel || n.textContent; }, bin = (n) => rows()[n].querySelector(".extra");`;
async function open({ width = 400, height = 560, scheme = "dark", sources = SOURCES, courses = {}, more = {} } = {}) {
  const page = await look("theme.css", { ...answers(all), ...more }, "center-window", width, height, scheme);
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `(${pretend})(); rig.view = ${JSON.stringify(limitsOf(sources))}; for (const [kind, one] of Object.entries(${JSON.stringify(courses)})) rig.set(kind, one);` });
  await page.send("Emulation.setFocusEmulationEnabled", { enabled: true }); // without it a windowless page hears no blur
  await page.go("", 200); await page.run(SETUP);
  return { ...page, run: (code) => page.run(TOOLS + code) };
}
const done = async (page) => { logs.push(...page.log); await page.close(); };
/** Nothing sticks out and no text is cut in half. */
const tidy = `const home = $(".accounts").getBoundingClientRect(), out = [];
  for (const n of document.querySelectorAll(".accounts *")) { const b = n.getBoundingClientRect(); if (b.width && !n.closest("svg, .aloud") && (b.left < home.left - 1 || b.right > home.right + 1)) out.push(n.className || n.tagName); if (b.width && n.matches("b, small, button, output") && n.scrollWidth > n.clientWidth + 1) out.push("cut: " + n.textContent); }
  return out;`;
const LINK = "https://auth.openai.com/oauth/authorize?state=1", DEVICE = "https://auth.openai.com/codex/device";

{ // ---- the look ----
  const steps = {
    start: [{}, {}], link: [{ codex: { on: true, link: LINK } }, {}], both: [{ codex: { on: true, link: DEVICE, code: "ABCD-12345" }, claude: { on: true } }, {}],
    trouble: [{ codex: { trouble: "Logowanie trwało za długo. Spróbuj jeszcze raz." }, claude: { on: true, leaving: true } }, {}],
    twin: [{ codex: { added: "codex-1" } }, { sources: SOURCES.toSpliced(3, 0, { id: "codex-1", who: "ania@example.com", usage: numbers, on: true }) }],
    lost: [{}, { sources: [SOURCES[0], { id: "claude-1", trouble: "signedOut" }, { id: "codex", trouble: "missing" }, { id: "gemini", trouble: "missing" }], more: { install_state: programs({ codex: { there: false }, gemini: { there: false } }) } }],
  };
  for (const [size, width] of [["side", 350], ["wide", 660]]) for (const scheme of ["dark", "light"]) for (const [name, [courses, more]] of Object.entries(steps)) {
    const page = await open({ width, height: size === "side" ? 780 : 660, scheme, courses, ...more });
    const seen = await page.run(tidy); ok(`the look, ${name}, ${size}, ${scheme}`, !seen.length, seen); await page.shot(`acc-${name}-${size}-${scheme}`); await done(page);
  }
}
{ // ---- the list ----
  const page = await open();
  const start = await page.run(`return [rows().map((n) => [...line(n), n.querySelector("input").checked, Boolean(n.querySelector(".extra"))]), $(".accounts > .tip:last-child").textContent]`);
  ok("every account, whose it is, and which ones can be removed", same(start[0], [["Claude", "ania@example.com", true, false], ["Claude", "praca@example.com", true, true], ["Codex", "ania@example.com", true, false], ["Gemini", "Brak programu Antigravity CLI", true, false]]) && /jedno konto naraz/.test(start[1]), start);
  const stay = await page.run(`const before = rows(), input = before[2].querySelector("input"); input.focus(); rig.view.sources.splice(2, 0, { ...rig.view.sources[1], id: "claude-2", who: "nowe@example.com" }); rig.view.sources[0].who = "inna@example.com"; rig.limits(); return [document.activeElement === input, before.every((n) => n.isConnected), rows().map((n) => line(n)[1])]`);
  ok("rows stay in place when numbers and accounts come", same(stay, [true, true, ["inna@example.com", "praca@example.com", "nowe@example.com", "ania@example.com", "Brak programu Antigravity CLI"]]), stay);
  const flip = await page.run(`rig.late.limits_show = 150; const input = rows()[0].querySelector("input"); input.click(); const seen = [input.checked]; rig.limits(); seen.push(input.checked); await rest(250); seen.push(input.checked, sent("limits_show").at(-1)); rig.late = {}; return seen`);
  ok("news from before a click does not flip the switch back", same(flip, [false, false, false, { id: "claude", on: false }]), flip);
  const no = await page.run(`rig.refuse.limits_show = "Nie udało się zapisać ustawień"; const input = rows()[0].querySelector("input"); input.click(); const at = input.checked; await rest(); rig.refuse = {}; return [at, input.checked, said.at(-1)]`);
  ok("a refusal puts the switch back and says why", same(no, [true, false, "Nie udało się zapisać ustawień"]), no); await done(page);
}
{ // ---- removing ----
  const page = await open({ sources: SOURCES.toSpliced(3, 0, { id: "codex-1", who: "firma@example.com", usage: numbers, on: true }) });
  const twice = await page.run(`bin(3).focus(); bin(3).click(); bin(3).click(); await rest(); const text = line(rows()[3])[1]; bin(3).blur(); return [text, sent("accounts_forget").length, line(rows()[3])[1], rows()[3].querySelector("input").checked]`);
  ok("a double click removes nothing", same(twice, ["Na pewno? Kliknij jeszcze raz", 0, "firma@example.com", true]), twice);
  await page.run(`bin(1).focus(); bin(1).click(); await rest(300)`); await page.shot("acc-sure"); const claude = await page.run(`const text = line(rows()[1])[1]; bin(1).blur(); return text`);
  ok("a Claude account also leaves the assistant, and the question says so", /asystenta/.test(claude), claude);
  const no = await page.run(`rig.refuse.accounts_forget = "Codex nie odpowiada"; bin(3).focus(); bin(3).click(); await rest(750); bin(3).click(); await rest(); rig.refuse = {}; return [rows().length, line(rows()[3])[1], said.at(-1), here()]`);
  ok("an account that could not be signed out stays", same(no, [5, "firma@example.com", "Codex nie odpowiada", "Usuń konto: Codex, firma@example.com"]), no);
  const gone = await page.run(`rig.late.accounts_forget = 200; bin(3).click(); await rest(750); bin(3).click(); await rest(); const between = [line(rows()[3])[1], rows()[3].querySelector("input").disabled]; bin(3).click(); await rest(300); return [between, sent("accounts_forget").slice(1), rows().map((n) => line(n)[1]), here()]`);
  ok("the second click signs out, removes and hands the keyboard on", same(gone, [["Wylogowuję…", true], [{ id: "codex-1" }], ["ania@example.com", "praca@example.com", "ania@example.com", "Brak programu Antigravity CLI"], "Pokazuj na pasku: Gemini, Antigravity CLI"]), gone); await done(page);
}
{ // ---- adding ----
  const page = await open();
  const begun = await page.run(`rig.late.accounts_add = 80; plus("Codex").focus(); plus("Codex").click(); const at = [course("codex"), here(), plus("Codex").disabled, plus("Claude").disabled]; await rest(200); rig.late = {}; return [at, course("codex"), sent("accounts_add")]`);
  ok("a click shows at once that something is happening", same(begun, [[["Przygotowuję logowanie do Codex", "Za chwilę otworzy się przeglądarka.", "", "Anuluj"], "Anuluj", true, false], ["Przygotowuję logowanie do Codex", "Za chwilę otworzy się przeglądarka.", "", "Anuluj"], [{ kind: "codex" }]]), begun);
  const link = await page.run(`rig.set("codex", { on: true, link: ${JSON.stringify(LINK)} }); const at = course("codex"); tool("codex", "Kopiuj link").click(); await rest(); const words = course("codex").at(-2); tool("codex", "Otwórz jeszcze raz").click(); await rest(); return [at[0], at.slice(3), words, copied, sent("accounts_open"), here()]`);
  ok("the browser step: copy the link, open again", same(link, ["Dokończ logowanie w przeglądarce", ["Anuluj", "Kopiuj link", "Otwórz jeszcze raz"], "Skopiowano", [LINK], [{ kind: "codex" }], "Anuluj"]), link);
  const late = await page.run(`fire("accounts", { turn: 1, courses: {} }); return course("codex")?.[0]`);
  ok("older news changes nothing", late === "Dokończ logowanie w przeglądarce", late);
  const two = await page.run(`plus("Claude").click(); await rest(); return [course("claude")[0], course("codex")[0], plus("Claude").disabled, here()]`);
  ok("Claude and Codex can sign in side by side", same(two, ["Przygotowuję logowanie do Claude", "Dokończ logowanie w przeglądarce", true, "Anuluj"]), two);
  const again = await page.run(`await rest(1700); const before = said.length; await __TAURI__.core.invoke("accounts_add", { kind: "codex" }).catch((why) => said.push(why)); return [said.slice(before), course("codex").slice(3)]`);
  ok("the second sign-in of one program is refused, the first goes on", same(again, [["Logowanie już trwa. Dokończ je w przeglądarce albo anuluj."], ["Anuluj", "Kopiuj link", "Otwórz jeszcze raz"]]), again);
  const code = await page.run(`rig.set("codex", { on: true, link: ${JSON.stringify(DEVICE)}, code: "ABCD-12345" }); const at = course("codex"); tool("codex", "Kopiuj kod").click(); await rest(); return [at[0], at[2], at.slice(3), copied.at(-1)]`);
  ok("the code step", same(code, ["Przepisz ten kod na stronie logowania", "ABCD-12345", ["Anuluj", "Kopiuj kod", "Kopiuj link", "Otwórz jeszcze raz"], "ABCD-12345"]), code);
  const left = await page.run(`tool("codex", "Anuluj").focus(); tool("codex", "Anuluj").click(); await rest(); const at = course("codex"); rig.set("codex"); return [at, course("codex"), here(), course("claude")[0], plus("Codex").disabled]`);
  ok("giving up cleans up and hands the keyboard back", same(left, [["Przerywam logowanie do Codex", "Sprzątam po nim, to potrwa chwilę.", ""], null, "Dodaj konto: Codex", "Przygotowuję logowanie do Claude", false]), left);
  const failed = await page.run(`rig.set("claude", { trouble: "Logowanie się nie udało. Spróbuj jeszcze raz." }); const at = course("claude"); tool("claude", "Spróbuj jeszcze raz").focus(); tool("claude", "Spróbuj jeszcze raz").click(); await rest(); return [at, course("claude")[0], here()]`);
  ok("a failure says why and can be tried again", same(failed, [["Nie udało się dodać konta Claude", "Logowanie się nie udało. Spróbuj jeszcze raz.", "", "Spróbuj jeszcze raz", "Zamknij"], "Przygotowuję logowanie do Claude", "Anuluj"]), failed);
  const added = await page.run(`rig.view.sources.splice(2, 0, { ...rig.view.sources[1], id: "claude-2", who: null, usage: null, on: true }); rig.limits(); rig.set("claude", { added: "claude-2" }); const at = [course("claude"), line(rows()[2])[1], rows()[2].querySelector("input").checked]; rig.view.sources[2].who = "nowe@example.com"; rig.limits(); const then = [course("claude").slice(0, 2), here()]; tool("claude", "Zamknij").click(); await rest(); return [at, then, course("claude"), here()]`);
  ok("a new account is on the list and on the bar, and then says whose it is", same(added, [[["Dodano konto Claude", "Jest już na liście powyżej.", "", "Zamknij"], "Konto dodane w Dockyard, nr 2", true], [["Dodano konto Claude", "nowe@example.com"], "Zamknij"], null, "Dodaj konto: Claude"]), added);
  const twin = await page.run(`rig.view.sources.splice(4, 0, { ...rig.view.sources[3], id: "codex-1", who: "ania@example.com" }); rig.limits(); rig.set("codex", { added: "codex-1" }); return [course("codex")[0], rows().map((n) => line(n)[1])[4]]`);
  ok("the same address twice is pointed out", same(twin, ["Ten adres jest już na liście", "ania@example.com, ten sam adres co wyżej"]), twin);
  const no = await page.run(`rig.set("codex"); rig.refuse.accounts_add = "Nie udało się przygotować miejsca na konto"; plus("Codex").focus(); plus("Codex").click(); await rest(); rig.refuse = {}; return [course("codex"), said.at(-1), here(), plus("Codex").disabled]`);
  ok("a refused start leaves nothing behind", same(no, [null, "Nie udało się przygotować miejsca na konto", "Dodaj konto: Codex", false]), no);
  const early = await page.run(`rig.late = { accounts_state: 150 }; accounts.ask(); rig.late = {}; plus("Codex").click(); const seen = new Set(); for (let i = 0; i < 25; i++) { seen.add(course("codex")?.[0] ?? "nothing"); await rest(10); } return [...seen]`);
  ok("an answer from before the click does not hide the sign-in", same(early, ["Przygotowuję logowanie do Codex"]), early); await done(page);
}
{ // ---- a low window ----
  const page = await open({ height: 420 });
  const seen = await page.run(`plus("Codex").click(); await rest(); rig.set("codex", { on: true, link: ${JSON.stringify(DEVICE)}, code: "ABCD-12345" }); await rest(); const [box, home] = [$('.course[data-kind="codex"]'), $("#page")].map((n) => n.getBoundingClientRect()); return [box.top >= home.top - 1, box.bottom <= home.bottom + 1]`);
  ok("the next step of a sign-in is scrolled into view", same(seen, [true, true]), seen); await page.shot("acc-low"); await done(page);
}
{ // ---- opened in the middle ----
  const page = await open({ courses: { codex: { on: true, link: LINK } } });
  const seen = await page.run(`return [course("codex")[0], plus("Codex").disabled, here()]`);
  ok("a page opened during a sign-in shows it and takes no keyboard", same(seen, ["Dokończ logowanie w przeglądarce", true, ""]), seen);
  const copy = await page.run(`rig.noClipboard = true; tool("codex", "Kopiuj link").click(); await rest(); return [said.at(-1), Boolean(tool("codex", "Kopiuj link"))]`);
  ok("a link that could not be copied", same(copy, ["Nie udało się skopiować", true]), copy); await done(page);
}
{ // ---- without the program ----
  const page = await open({ sources: [SOURCES[0], { id: "codex", trouble: "missing" }], more: { install_state: programs({ codex: { there: false } }) } });
  const seen = await page.run(`const get = rows()[1].querySelector(".quiet"); return [plus("Codex").disabled, plus("Claude").disabled, $(".accounts > .tip").textContent, get.textContent, get.checkVisibility(), $(".accounts > .terms").checkVisibility(), $(".accounts > .tip:last-child").checkVisibility()]`);
  ok("without Codex there is nothing to sign in with, and the page says so", same(seen, [true, false, "Żeby dodać konto, najpierw zainstaluj: Codex.", "Zainstaluj", true, true, false]), seen);
  const there = await page.run(`fire("install", ${JSON.stringify(programs())}); rig.view.sources[1].trouble = "signedOut"; rig.limits(); return [plus("Codex").disabled, $(".accounts > .tip").checkVisibility(), rows()[1].querySelector(".quiet").checkVisibility(), line(rows()[1])[1]]`);
  ok("once it is installed, an account can be added", same(there, [false, false, false, "Codex czeka na logowanie"]), there); await done(page);
}
console.log(logs.filter((l) => !l.includes("favicon"))); end();
