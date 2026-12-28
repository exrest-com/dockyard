// The Connections section in Dockyard Center: connecting a calendar (ui/center-calendars.js), a refusal, a slow answer, changing the name and the colour,
// disconnecting, and the tiles that lead to the pages in Widgets (ui/center-links.js). Nothing is asked for real: the program is made up.
import { end, look } from "./preview.mjs"; import { all, answers, calendarOf } from "./computer.mjs";
const ok = (name, good, extra = "") => { console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(extra)); if (!good) process.exitCode = 1; };
const SECRET = "https://calendar.google.com/calendar/ical/ania%40example.com/private-0123456789abcdef/basic.ics", logs = [];

/** What src/calendars.rs does. `late` holds an answer back, `refuse` turns a command down. */
function pretend(calendars) {
  const plain = __TAURI__.core.invoke, rig = (window.rig = { calendars, late: 0, refuse: null }), copy = () => structuredClone({ calendars: rig.calendars, most: 8 });
  const does = {
    calendars_state: copy,
    calendars_add: () => { const id = Math.max(0, ...rig.calendars.map((one) => one.id)) + 1; rig.calendars.push({ id, name: "Praca", color: "teal", on: true, host: "calendar.google.com", seen: Math.floor(Date.now() / 1000), busy: false, trouble: null }); fire("calendars", copy()); return id; },
    calendars_change: ({ id, change: { option, value } }) => { rig.calendars.find((one) => one.id === id)[option] = option === "name" ? value || "Praca" : value; fire("calendars", copy()); return null; },
    calendars_remove: ({ id }) => { rig.calendars = rig.calendars.filter((one) => one.id !== id); fire("calendars", copy()); return null; },
  };
  __TAURI__.core.invoke = async (name, args) => {
    if (!does[name]) return plain(name, args);
    calls.push([name, structuredClone(args)]);
    if (name !== "calendars_state" && rig.late) await new Promise((r) => setTimeout(r, rig.late));
    if (name !== "calendars_state" && rig.refuse) throw rig.refuse;
    return does[name](args ?? {});
  };
}
const TOOLS = `const $ = (what) => document.querySelector(what), rest = (ms = 80) => new Promise((r) => setTimeout(r, ms)), sent = (name) => calls.filter(([one]) => one === name).map(([, args]) => args);
  const seen = (n) => Boolean(n?.checkVisibility()), home = $(".calendars") ?? document.createElement("div"), address = home.querySelector(".lead-in input"), [join] = home.querySelectorAll('.lead-in [type="submit"]'), more = home.querySelector('.panel > .card > .quiet[aria-expanded]');
  const rows = () => [...home.querySelectorAll(".linked")].map((n) => [n.querySelector("b").textContent, n.querySelector("small").textContent, n.querySelector(".tone-mark").className.replace("tone-mark tone-", ""), n.querySelector('[role="switch"]').checked ? "on" : "off"].join(" | "));
  const now = () => ({ rows: rows(), about: more.closest(".card").querySelector("small").textContent, form: seen(address), more: seen(more) && more.textContent, other: seen(home.querySelector(":scope > .tip")), risk: seen(home.querySelector(":scope > .terms")), value: address.value, note: $("#note").textContent, dot: $('[role="tab"][aria-selected="true"]').classList.contains("on"), focus: document.activeElement?.ariaLabel || document.activeElement?.textContent });
  const cut = () => [...home.querySelectorAll("b, small, button, li, p, input")].filter((n) => seen(n) && n.tagName !== "INPUT" && n.scrollWidth > n.clientWidth + 1).map((n) => n.textContent);
  const out = () => { const box = home.getBoundingClientRect(); return [...home.querySelectorAll("*")].filter((n) => seen(n) && !n.closest("svg")).filter((n) => { const b = n.getBoundingClientRect(); return b.left < box.left - 1 || b.right > box.right + 1; }).map((n) => n.className || n.tagName); };
  const tile = (name) => [...document.querySelectorAll('[role="tab"]')].find((n) => n.textContent.trim() === name && seen(n)), press = (key) => document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));`;
async function open(calendars = [], { width = 748, height = 700, scheme = "dark", more = {}, parts = all, section = 3, label = "center" } = {}) {
  const page = await look("theme.css", { ...answers(parts), ...more }, label, width, height, scheme);
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `(${pretend})(${JSON.stringify(calendars)});` });
  await page.send("Emulation.setFocusEmulationEnabled", { enabled: true });
  await page.go(`http://127.0.0.1:${process.env.PREVIEW_PORT ?? 9555}/center.html`, 400);
  await page.run(`const rest = (ms) => new Promise((r) => setTimeout(r, ms)); document.querySelectorAll(".section")[${section}].click(); await rest(500);`);
  return { ...page, run: (code) => page.run(TOOLS + code) };
}
const done = async (page) => { logs.push(...page.log.filter((line) => !line.includes("favicon"))); await page.close(); };
const two = [calendarOf(1, "Praca", "teal"), calendarOf(2, "Rodzina i dom, wspólny kalendarz na cały rok", "amber", { host: "outlook.live.com" })];

{ const page = await open(); const s = await page.run(`return { ...now(), cut: cut(), out: out(), tabs: [...document.querySelectorAll('[role="tab"]')].filter(seen).map((n) => n.textContent), title: $("#title").textContent, kind: address.type }`);
  ok("the section", s.title === "Połączenia" && s.tabs.join() === "Kalendarz,OpenBot,GitHub,Konta AI,Odtwarzacz" && s.form && s.other && s.risk && !s.more && !s.dot && s.kind === "password" && !s.cut.length && !s.out.length, s); await page.shot("center-links-form"); await done(page); }
/* ---- connecting ---- */
{ const page = await open(); let s = await page.run(`join.click(); await rest(); return { ...now(), sent: sent("calendars_add") }`); ok("an empty form only shows where to write", !s.sent.length && s.focus === "Adres kalendarza w formacie iCal", s);
  s = await page.run(`google = [...home.querySelectorAll("button")].find((n) => n.textContent === "Otwórz ustawienia Google"); google.click(); await rest(); return sent("calendars_google").length`); ok("a button opens the Google settings", s === 1, s);
  s = await page.run(`rig.refuse = "Pod tym adresem nie ma kalendarza"; address.value = "${SECRET}"; join.click(); await rest(); return now()`);
  ok("a refusal is said and what was pasted stays", s.form && s.note === "Pod tym adresem nie ma kalendarza" && s.value === SECRET && !s.rows.length && s.focus === "Adres kalendarza w formacie iCal", s);
  s = await page.run(`rig.refuse = null; rig.late = 300; join.click(); await rest(60); const during = { ...now(), off: join.ariaDisabled, held: address.readOnly }; join.click(); await rest(500); return { during, ...now(), sent: sent("calendars_add"), html: document.documentElement.outerHTML.includes("private-") }`);
  ok("a slow answer is waited for and asked once", s.during.about === "Sprawdzam adres…" && s.during.off === "true" && s.during.held && s.during.note === "" && s.sent.length === 2 && s.sent[1].address === SECRET, s);
  ok("then the calendar is on the list and the address nowhere on the page", s.rows.length === 1 && /^Praca \| calendar\.google\.com, sprawdzono o \d\d?:\d\d \| teal \| on$/.test(s.rows[0]) && !s.form && !s.other && s.risk && s.more === "Dodaj" && s.value === "" && !s.html && s.dot && s.focus === "Zmień nazwę albo kolor: Praca", s);
  s = await page.run(`rig.late = 0; more.click(); await rest(); const first = now(); address.value = "x"; more.click(); await rest(); return { first, ...now() }`); ok("adding another one unfolds and folds", s.first.form && s.first.other && s.first.more === "Anuluj" && s.first.focus.startsWith("Adres") && !s.form && s.value === "", s);
  s = await page.run(`rig.late = 200; more.click(); await rest(); address.value = "${SECRET}"; join.click(); await rest(40); more.click(); await rest(40); const during = now(); await rest(400); return { during, ...now() }`); ok("what is being checked is not called off halfway", s.during.form && s.during.about === "Sprawdzam adres…" && s.rows.length === 2 && !s.form, s); await done(page); }

/* ---- changing ---- */
{ const page = await open(two); let s = await page.run(`return { ...now(), cut: cut(), out: out() }`); ok("two calendars, the form is folded", s.rows.length === 2 && !s.form && s.dot && !s.cut.length && !s.out.length, s); await page.shot("center-links-list");
  s = await page.run(`[pen, bin] = home.querySelectorAll(".extra"); box = home.querySelector(".linked"); [field] = box.querySelectorAll('[type="text"]'); picks = [...box.querySelectorAll('[role="radio"]')]; pen.click(); await rest(); const open = [seen(field), pen.ariaExpanded, document.activeElement === field, field.value, picks.find((n) => n.ariaChecked === "true").title]; field.value = "  Biuro "; field.blur(); field.dispatchEvent(new Event("change")); await rest(); return { open, ...now(), sent: sent("calendars_change") }`);
  ok("a new name", s.open.join() === "true,true,true,Praca,Morski" && s.rows[0].startsWith("Biuro |") && JSON.stringify(s.sent) === '[{"id":1,"change":{"option":"name","value":"Biuro"}}]', s);
  s = await page.run(`field.value = ""; field.dispatchEvent(new Event("change")); await rest(); return { ...now(), value: field.value }`); ok("without a name the calendar's own comes back", s.rows[0].startsWith("Praca |") && s.value === "Praca", s);
  s = await page.run(`rig.late = 200; picks[5].click(); await rest(40); const at = rows()[0]; await rest(300); picks[5].focus(); press("ArrowRight"); await rest(300); return { at, ...now(), sent: sent("calendars_change").slice(-2).map((a) => a.change.value), tab: picks.filter((n) => n.tabIndex === 0).length }`);
  ok("a colour shows at once, also with the arrows", s.at.includes("| pink |") && s.rows[0].includes("| violet |") && s.sent.join() === "pink,violet" && s.focus === "Fioletowy" && s.tab === 1, s); await page.shot("center-links-edit");
  s = await page.run(`rig.late = 0; press("Escape"); await rest(); return { ...now(), open: seen(field), closed: sent("close_popup").length }`); ok("Escape folds only the name and the colours", !s.open && !s.closed && s.focus.startsWith("Zmień nazwę"), s);
  s = await page.run(`[flip] = box.querySelectorAll('[role="switch"]'); flip.click(); await rest(); const off = rows()[0]; rig.refuse = "Nie udało się zapisać"; flip.click(); await rest(); return { off, ...now() }`); ok("a switch, and one that was not saved", s.off === "Praca | calendar.google.com, wydarzenia ukryte | violet | off" && s.rows[0].endsWith("off") && s.note === "Nie udało się zapisać", s);
  s = await page.run(`rig.refuse = null; bin.focus(); bin.click(); await rest(); const doubt = rows()[0]; bin.click(); await rest(); const quick = sent("calendars_remove").length; bin.blur(); await rest(); const calm = rows()[0]; bin.focus(); bin.title = ""; bin.click(); await rest(); const called = bin.ariaLabel; bin.dispatchEvent(new PointerEvent("pointerleave", { pointerType: "touch" })); await rest(760); bin.click(); await rest(); return { called, doubt, quick, calm, ...now(), sent: sent("calendars_remove") }`);
  ok("disconnecting asks first, and a finger can answer", s.called === "Odłącz: Praca" && s.doubt.includes("Na pewno? Kliknij jeszcze raz") && s.quick === 0 && !s.calm.includes("Na pewno") && s.sent.length === 1 && s.sent[0].id === 1 && s.rows.length === 1 && s.focus === "Dodaj", s);
  s = await page.run(`rig.calendars = []; fire("calendars", { calendars: [], most: 8 }); await rest(); return now()`); ok("a change made in the other Center is seen", !s.rows.length && s.form && !s.dot && !s.more, s); await done(page); }

/* ---- trouble, a full list, a part that is off ---- */
{ const eight = Array.from({ length: 8 }, (_, i) => calendarOf(i + 1, `Kalendarz ${i + 1}`, ["accent", "teal", "green", "amber", "coral", "pink", "violet", "slate"][i])); eight[0].trouble = "Adres przestał działać. Skopiuj nowy i połącz kalendarz jeszcze raz"; Object.assign(eight[1], { seen: null, busy: true });
  const page = await open(eight, { parts: { ...all, calendar: false }, scheme: "light" }); let s = await page.run(`lack = home.firstChild; const had = seen(lack) && lack.innerText; lack.querySelector("button").click(); await rest(); return { had, after: seen(lack), set: sent("center_set"), ...now(), cut: cut() }`);
  ok("trouble says when it last worked, and eight are enough", s.rows[0].startsWith("Kalendarz 1 | Adres przestał działać. Skopiuj nowy i połącz kalendarz jeszcze raz. Ostatnio wczytany o ") && s.rows[1].includes("Wczytuję wydarzenia…") && s.about.startsWith("Połączono już 8") && !s.more && !s.form && !s.cut.length, s);
  ok("a calendar that is off can be turned on here", s.had.startsWith("Kalendarz pod zegarem jest wyłączony") && !s.after && s.set[0].part === "calendar" && s.set[0].on, s); await page.shot("center-links-eight"); await done(page); }

/* ---- the other tiles, and the gear ---- */
{ const page = await open(two); let s = await page.run(`const all = {}; for (const [name, id] of [["OpenBot", "openbot"], ["GitHub", "github"], ["Konta AI", "limits"], ["Odtwarzacz", "music"]]) { document.querySelectorAll(".section")[3].click(); tile(name).click(); await rest(120); const card = [...document.querySelectorAll(".tab-page .card")].find(seen); const about = card.querySelector("small").textContent; card.querySelector("button").click(); await rest(900); const spot = [...document.querySelectorAll(".called")]; all[id] = [about, $("#title").textContent, $('.page [role="tab"][aria-selected="true"]').textContent, spot.length > 0 && spot.every(seen)].join(" | "); } return all`);
  ok("every tile says how it is and leads to the page in Widgets", s.openbot === "OpenBot z tego komputera | Widgety | OpenBot | true" && s.github === "Połączono przez GitHub CLI | Widgety | GitHub | true" && s.limits === "Połączono: Claude (2) | Widgety | Limity | true" && s.music === "YouTube Music: Aeri | Widgety | Muzyka | true", s);
  s = await page.run(`document.querySelectorAll(".section")[3].click(); await rest(); return $('.page [role="tab"][aria-selected="true"]').textContent`); ok("the section remembers its tile", s === "Odtwarzacz", s); await done(page); }
{ const page = await open(two, { more: { left_note: { section: 3, at: "calendar" } } }); const s = await page.run(`document.querySelectorAll(".section")[0].click(); await rest(1900); const before = $(".called"); fire("center-section", 3); await rest(400); return { ...now(), title: $("#title").textContent, called: !before && $(".called") === home.querySelector(".panel:has(.linked)"), note: sent("leave_note").some(({ note }) => note.at === null) }`); ok("the gear of the pop-up leads to the calendars", s.title === "Połączenia" && s.called && s.note, s); await done(page); }
{ const page = await open([], { more: { openbot_state: null, openbot_server: "signal.example.org", github_news: { on: true, ready: false, trouble: { kind: "signedOut" } }, limits_state: null, music_state: null } }); const s = await page.run(`return [...document.querySelectorAll(".tab-page > .card small")].map((n) => n.textContent).slice(-4)`); ok("what is missing is said too", s.join() === "Połączono z serwerem: signal.example.org,GitHub CLI czeka na logowanie,Nie połączono żadnego konta,Nie wybrano odtwarzacza", s); await done(page); }
{ const page = await open(two, { width: 1180, height: 820, label: "center-window", scheme: "light" }), s = await page.run(`more.click(); await rest(); return { ...now(), cut: cut(), out: out(), menu: [...document.querySelectorAll(".section")].map((n) => n.textContent).join() }`); ok("the large window has the same", s.rows.length === 2 && s.form && !s.cut.length && !s.out.length && s.menu === "Wygląd,Nakładki,Widgety,Połączenia,Wentylatory,Asystent,Program", s); await page.shot("center-links-window"); await done(page); }
console.log(logs); end();
