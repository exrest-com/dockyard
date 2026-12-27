// The pop-up under the clock: as before without a calendar, and with calendars the dots, the list, choosing a day, trouble and Google Meet.
// The events are made up; what a real file gives is checked by the tests of crates/calendar.
import { end, look, sleep, style } from "./preview.mjs"; import { calendarOf } from "./computer.mjs";
const ok = (what, right, seen) => { if (!right) process.exitCode = 1; console.log(right ? "ok  " : "BAD ", what, right ? "" : JSON.stringify(seen)); };
const NOW = [2026, 11, 27, 10, 20], logs = []; // Sunday
/** Every page thinks it is this moment. The page can move it with `ahead`, in minutes. */
const still = `{ const Real = Date; window.ahead = 0; const now = () => +new Real(${NOW}) + ahead * 60000; window.Date = class extends Real { constructor(...a) { super(...(a.length ? a : [now()])); } static now() { return now(); } }; }`;
const SEEN = Math.floor(new Date(...NOW) / 1000) - 300;
const three = [calendarOf(1, "Praca", "accent", { seen: SEEN }), calendarOf(2, "Dom", "amber", { seen: SEEN }), calendarOf(3, "Święta w Polsce", "violet", { seen: SEEN })];
const ev = (calendar, title, start, end, more = {}) => ({ calendar, title, place: null, meeting: null, start, end, whole: !start.includes("T") || start.endsWith("T00:00:00"), ...more });
const MEET = "https://meet.google.com/abc-defg-hij";
const some = [
  ev(1, "Przegląd tygodnia", "2026-12-27T08:00:00", "2026-12-27T09:00:00"),
  ev(1, "Rozmowa z zespołem o planach na pierwszy kwartał", "2026-12-27T10:00:00", "2026-12-27T11:00:00", { meeting: MEET, place: "Sala konferencyjna na trzecim piętrze" }),
  ev(2, "Obiad u babci", "2026-12-27T14:00:00", "2026-12-27T16:30:00", { place: "Lipowa 8" }),
  ev(3, "Drugi dzień świąt", "2026-12-26T00:00:00", "2026-12-27T00:00:00"),
  ev(2, "Narty", "2026-12-28T00:00:00", "2026-12-31T00:00:00", { place: "Szczyrk" }),
  ev(1, "Nocne wdrożenie", "2026-12-28T22:00:00", "2026-12-29T02:00:00"),
  ev(1, "Telefon", "2026-12-29T09:15:00", "2026-12-29T09:15:00", { meeting: MEET }),
  ev(3, "Nowy Rok", "2027-01-01T00:00:00", "2027-01-02T00:00:00"),
  ev(1, "<img src=x onerror=alert(1)>", "2026-12-10T12:00:00", "2026-12-10T13:00:00"),
  ev(2, null, "2026-12-10T12:00:00", "2026-12-10T13:00:00"), ev(3, "Dzień", "2026-12-10T00:00:00", "2026-12-11T00:00:00"),
];
/** Gives only events from the days it is asked about, with a day to spare, as the program does. */
function pretend(list) {
  const plain = __TAURI__.core.invoke; window.list = list; window.late = 0;
  __TAURI__.core.invoke = async (name, args) => {
    if (name !== "calendar_events") return plain(name, args);
    calls.push([name, args]); const wait = window.late; window.late = 0;
    const found = window.list.filter(({ start, end }) => +new Date(start) / 1000 < args.to + 86400 && +new Date(end) / 1000 > args.from - 86400);
    if (wait) await new Promise((r) => setTimeout(r, wait));
    return structuredClone(found);
  };
}
async function open(calendars, { scheme = "dark", list = some, more = {}, height = 780 } = {}) {
  const page = await look("theme.css", { current_popup: "calendar", popup_corner: [300, 0], calendars_state: { calendars, most: 8 }, ...more }, "calendar", 356, height, scheme);
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `${still} (${pretend})(${JSON.stringify(list)});` });
  await page.send("Emulation.setFocusEmulationEnabled", { enabled: true });
  await page.go(`http://127.0.0.1:${process.env.PREVIEW_PORT ?? 9555}/calendar.html`, 300);
  for (let i = 0; i < 60 && !(await page.run(`return getComputedStyle(document.body).opacity === "1" && calls.some(([n, a]) => n === "quick_fit" && a.height)`)); i++) await sleep(50);
  return { ...page, run: (code) => page.run(TOOLS + code) };
}
const TOOLS = `const $ = (what) => document.querySelector(what), rest = (ms = 60) => new Promise((r) => setTimeout(r, ms)), sent = (name) => calls.filter(([one]) => one === name).map(([, args]) => args);
  const seen = (n) => Boolean(n?.checkVisibility()), day = (y, m, d) => $('[data-day="' + +new Date(y, m - 1, d) + '"]'), press = (key) => document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  const rows = () => [...document.querySelectorAll("#agenda > *")].map((n) => n.tagName === "ARTICLE" ? [[...n.querySelectorAll("time span")].map((one) => one.textContent).join("-"), n.querySelector("b").textContent, n.querySelector("small")?.textContent, n.classList.contains("goes") && "goes", n.classList.contains("over") && "over", n.querySelector(".join") && "join"].filter(Boolean).join(" | ") : "# " + n.textContent);
  const dots = (n) => [...(n?.querySelectorAll(".dots i") ?? [])].map((one) => one.className.replace("tone-", "")).join();
  const now = () => { const b = document.body.getBoundingClientRect(); return { events: seen($("#events")), when: $("#when").textContent, rows: rows(), near: seen($("#near")), fault: seen($("#fault")) ? $("#fault").innerText : null, height: Math.round(b.height), below: Math.round(innerHeight - b.bottom), fit: sent("quick_fit").filter((a) => a.height).at(-1)?.height, month: $("#month").textContent, focus: document.activeElement?.ariaLabel || document.activeElement?.id || null }; };
  const cut = () => [...document.querySelectorAll("#agenda time span, #events header *, .join, #dates > *")].filter((n) => seen(n) && !n.closest("svg") && n.scrollWidth > n.clientWidth + 1).map((n) => n.textContent);`;
const done = async (page) => { logs.push(...page.log.filter((line) => !line.includes("favicon"))); await page.close(); };

{ const page = await open([]); await sleep(300); const s = await page.run(`return { ...now(), buttons: document.querySelectorAll("#dates button, #dates [data-day]").length, scroll: document.documentElement.scrollHeight - innerHeight, asked: sent("calendar_events").length + sent("calendars_check").length, cells: document.querySelectorAll("#dates span").length }`);
  ok("without a calendar it is the same small month", !s.events && s.height === 384 && s.below === 10 && s.fit === 384 && !s.buttons && !s.asked && s.cells === 49, s); await page.shot("calendar-none"); await done(page); }
const mac = { more: { look: { style: style("macos"), docked: true, explorer: "columns" } } };
for (const [name, extra] of [["dark", {}], ["light", { scheme: "light" }], ["mac-dark", mac], ["mac-light", { ...mac, scheme: "light" }]]) {
  const page = await open(three, extra); await sleep(300); let s = await page.run(`return { ...now(), cut: cut(), top: Math.round(document.body.getBoundingClientRect().top), dots: [[10, 26, 27, 28, 29, 30, 31].map((d) => dots(day(2026, 12, d))).join(" "), dots(day(2027, 1, 1))], checked: sent("calendars_check").length }`);
  ok(`what comes next, ${name}`, s.when === "Najbliższe" && s.rows.join("; ") === "# Dziś; 10:00-11:00 | Rozmowa z zespołem o planach na pierwszy kwartał | Trwa, Sala konferencyjna na trzecim piętrze | goes | join; 14:00-16:30 | Obiad u babci | Lipowa 8; # Jutro; Cały-dzień | Narty | Szczyrk; od-22:00 | Nocne wdrożenie" && !s.near && !s.fault && !s.cut.length && s.checked === 1, s);
  ok(`dots and size, ${name}`, s.dots[0] === "accent,amber,violet violet accent,amber accent,amber accent,amber amber " && s.dots[1] === "violet" && s.fit === s.height && s.height <= 760 && (name.startsWith("mac") ? s.top : s.below) === 10, s); await page.shot(`calendar-${name}`);
  const before = s.height; s = await page.run(`day(2026, 12, 10).click(); await rest(250); return { ...now(), html: document.querySelectorAll("#agenda img").length, pressed: day(2026, 12, 10).ariaPressed, label: day(2026, 12, 10).ariaLabel }`);
  ok(`a chosen day, ${name}`, s.when === "Czwartek, 10 grudnia" && s.rows.join("; ") === "Cały-dzień | Dzień; 12:00-13:00 | Bez tytułu; 12:00-13:00 | <img src=x onerror=alert(1)>" && s.near && !s.html && s.pressed === "true" && s.label === "czwartek, 10 grudnia 2026, 3 wydarzenia" && s.height === before, s); await page.shot(`calendar-day-${name}`); await done(page); }

/* ---- choosing ---- */
{ const page = await open(three); await page.run(`await rest(200)`); let s = await page.run(`day(2026, 12, 27).click(); await rest(); return now()`); ok("today chosen shows also what is over", s.when === "Dziś" && s.rows[0] === "08:00-09:00 | Przegląd tygodnia | over" && s.rows[1].endsWith("goes | join") && s.rows.length === 3, s);
  s = await page.run(`day(2026, 12, 27).click(); await rest(); return now()`); ok("a second click goes back", s.when === "Najbliższe" && !s.near, s);
  s = await page.run(`day(2026, 12, 24).click(); await rest(); const empty = now(); $("#near").click(); await rest(); return { empty, after: now() }`); ok("an empty day, and the button back", s.empty.rows.join() === "# Brak wydarzeń" && s.after.when === "Najbliższe", s);
  s = await page.run(`day(2026, 12, 27).focus(); press("ArrowLeft"); press("ArrowUp"); const at = document.activeElement.ariaLabel; press("ArrowUp"); press("ArrowUp"); press("ArrowUp"); await rest(120); return { at, ...now(), stops: document.querySelectorAll('#dates [tabindex="0"]').length }`); ok("arrows walk over the days and past the edge of the month", s.at.startsWith("sobota, 19 grudnia") && s.month === "listopad 2026" && s.focus.startsWith("sobota, 28 listopada") && s.stops === 1, s);
  s = await page.run(`$("#month").click(); await rest(); day(2027, 1, 1).click(); await rest(); const chosen = now().rows; $("#forward").click(); await rest(150); const still = now(); $("#forward").click(); await rest(150); return { chosen, still, after: now() }`); ok("another month keeps the chosen day only while it is seen", s.chosen.join() === "Cały-dzień | Nowy Rok" && s.still.when === "Piątek, 1 stycznia" && s.still.month === "styczeń 2027" && s.after.when === "Najbliższe" && s.after.rows.length === 6, s);
  s = await page.run(`late = 300; $("#back").click(); $("#month").click(); await rest(450); return { ...now(), dots: dots(day(2026, 12, 27)) }`); ok("a late answer about another month changes nothing", s.month === "grudzień 2026" && s.dots === "accent,amber", s);
  s = await page.run(`document.querySelector(".join").click(); $("#setup").click(); return [sent("calendar_join"), sent("widget_settings")]`); ok("joining a call, and the gear", s[0].length === 1 && s[0][0].address === MEET && s[1][0].widget === "calendar", s);
  s = await page.run(`const nodes = [...document.querySelectorAll("#agenda article, #dates > *")]; fire("calendars", { calendars: ${JSON.stringify(three)}, most: 8 }); await rest(120); const same = nodes.every((n) => n.isConnected); ahead = 60; fire("open", "calendar"); await rest(200); return { same, ...now() }`); ok("the same news leaves the list alone, and time moves it", s.same && s.rows[1].startsWith("14:00") && !s.rows.some((one) => one.includes("goes")) && s.rows.slice(5).join("; ") === "# Wtorek, 29 grudnia; Cały-dzień | Narty | Szczyrk; do-02:00 | Nocne wdrożenie; 09:15 | Telefon | join", s);
  s = await page.run(`fire("calendars", { calendars: [], most: 8 }); await rest(250); return { ...now(), buttons: document.querySelectorAll("#dates button").length }`); ok("without the last calendar it is the small month again", !s.events && s.height === 384 && s.fit === 384 && !s.buttons, s); await done(page); }

/* ---- trouble, waiting, nothing, a lot, a low screen ---- */
{ const lost = "Nie udało się połączyć. Dockyard spróbuje ponownie", page = await open([{ ...three[0], trouble: lost }, { ...three[1], on: false }]), s = await page.run(`await rest(200); return now()`); ok("trouble is said and the last events stay", s.rows.length > 3 && s.fault === "Praca: Nie udało się połączyć. Dockyard spróbuje ponownie. Ostatnio wczytany o 10:15", s); await page.shot("calendar-trouble"); await done(page); }
{ const page = await open([calendarOf(1, "Praca", "teal", { seen: null, busy: true })], { list: [] }); let s = await page.run(`await rest(200); return now()`); ok("the first answer is waited for", s.rows.join() === "# Wczytuję wydarzenia…", s);
  s = await page.run(`fire("calendars", { calendars: [${JSON.stringify(calendarOf(1, "Praca", "teal"))}], most: 8 }); await rest(200); return now()`); ok("nothing in two weeks", s.rows.join() === "# Brak wydarzeń w najbliższych dwóch tygodniach", s); await page.shot("calendar-empty");
  s = await page.run(`fire("calendars", { calendars: [${JSON.stringify(calendarOf(1, "Praca", "teal", { seen: null, trouble: "Adres przestał działać" }))}], most: 8 }); await rest(200); return now()`); ok("without any answer it does not say that there is nothing", !s.rows.length && s.fault === "Praca: Adres przestał działać", s); await done(page); }
{ const many = Array.from({ length: 30 }, (_, i) => ev(1, `Spotkanie numer ${i + 1} z bardzo długim tytułem, który zajmuje więcej niż dwa wiersze i musi się gdzieś skończyć`, `2026-12-27T${String(11 + (i % 12)).padStart(2, "0")}:00:00`, `2026-12-27T${String(11 + (i % 12)).padStart(2, "0")}:30:00`));
  const page = await open(three, { list: many, height: 560 }), s = await page.run(`await rest(200); const list = $("#agenda"); return { ...now(), scrolls: list.scrollHeight > list.clientHeight, foot: Math.round($("#notifications").getBoundingClientRect().bottom), room: innerHeight, cut: cut() }`); ok("a lot of events scroll on a low screen", s.scrolls && s.height === 540 && s.foot <= s.room - 10 && !s.cut.length, s); await page.shot("calendar-many"); await done(page); }
console.log(logs); end();
