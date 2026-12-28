// Updates in Dockyard Center: no new version, a new one, notes, progress, trouble, double-click and late answers. All data is made up.
import { look, sleep, end } from "./preview.mjs"; import { all, answers, CENTER, seenOrNot } from "./computer.mjs";
const ok = (name, good, extra = "") => console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(extra));
const state = (more = {}) => ({ version: "0.1.0", available: null, checked: true, busy: null, trouble: null, ...more });
const news = { version: "0.2.0", when: "2026-12-25T10:00:00Z", notes: "- Wentylatory z własną krzywą\n- <img src=x onerror=\"window.harm = 1\"> <b>pogrubienie</b> zostaje tekstem\n- Aktualizacje z Centrum" };
const see = `const row = [...document.querySelectorAll("#page .card")].find((c) => c.querySelector("b").textContent === "Aktualizacja"); const [about, renew] = row.querySelectorAll(".act"); const seen = (n) => n.offsetHeight > 0;
 const text = (s) => { const n = row.querySelector(s); return seen(n) ? n.innerText : null; };
 const tab = document.querySelectorAll(".section")[document.querySelectorAll(".section").length - 1];`;
const now = (page) => page.run(`${see} return { row: seen(row), status: row.querySelector("span small").textContent, button: seen(renew) ? renew.textContent : null, enabled: !renew.disabled, about: seen(about), notes: text(".notes"), fault: text(".fault"), dot: tab.classList.contains("news"), cut: [...row.querySelectorAll("b, span small, .act")].filter((n) => seen(n) && (n.scrollWidth > n.clientWidth + 1 || n.offsetHeight > 31)).map((n) => n.textContent) }`);
const calls = (page, name) => page.run(`return calls.filter(([x]) => x === "${name}").length`);
const click = (page, what) => page.run(`${see} ${what}.click()`);
const send = (page, more) => page.run(`fire("update", ${JSON.stringify(state(more))})`);
/** The older notes come from the program, so on a busy computer they can be late. */
const written = (page, version) => page.run(`${see} for (let i = 0; i < 100 && !row.querySelector(".notes h3")?.textContent.includes("${version}"); i++) await new Promise((r) => setTimeout(r, 50))`);
const clip = { x: 226, y: 0, width: 440, height: 480, scale: 1.6 };
const history = [{ version: null, notes: "- Już w programie, a bez wydania", when: "" }, { version: "0.1.0", notes: "Pierwsze wydanie.\n\n- Pasek i półka\n- Długi punkt,\n  który ma drugi wiersz", when: "" }, { version: "0.0.9", notes: "- Próba", when: "" }];
async function open(first, scheme, more = {}) {
  const page = await look("center.html", { ...answers(all), update_history: history, update_state: first, ...CENTER, ...more }, "center-window", 1180, 800, scheme);
  await page.run(seenOrNot);
  await page.run(`const s = document.querySelectorAll(".section"); s[s.length - 1].click(); await new Promise((r) => setTimeout(r, 400))`);
  return page;
}

const P = await open(state());
{ const s = await now(P); ok("no new version", s.status === "Masz najnowszą wersję 0.1.0" && s.button === "Sprawdź" && s.about && !s.fault && !s.dot && !s.cut.length, s); }
await P.shot("u-none");
await sleep(750);
await P.run(`window.slow = { update_check: 250 }`); await click(P, "renew"); await click(P, "renew"); await sleep(60);
{ const s = await now(P); ok("checking", s.status === "Sprawdzam…" && !s.enabled, s); }
await send(P, { available: news }); await P.run(`window.slow = {}`); await sleep(400);
ok("a double-click asks once", (await calls(P, "update_check")) === 1);
{ const s = await now(P); ok("there is a new version", s.status === "Czeka wersja 0.2.0" && s.button === "Zaktualizuj" && s.enabled && s.about && s.dot && s.notes === null && !s.cut.length, s); }
await P.shot("u-new"); await P.shot("u-new-window");
await click(P, "about");
await written(P, "0.2.0");
{ const s = await now(P); ok("notes are plain text", s.notes.includes("<b>pogrubienie</b>") && s.notes.includes("25 grudnia 2026") && (await P.run(`${see} return !row.querySelector(".notes :not(h3, p, ul, li, details, summary)") && !window.harm`)), s.notes); }
ok("each change is its own item, and what is already here stands below", (await P.run(`${see} return [...row.querySelectorAll(".notes h3")].map((n) => n.textContent + ":" + (n.nextElementSibling.tagName === "UL" ? n.nextElementSibling : n.nextElementSibling.nextElementSibling).children.length).join("|")`)) === "Wersja 0.2.0, 25 grudnia 2026:3|Masz też zmiany sprzed następnego wydania:1|Masz wersję 0.1.0:2|Wersja 0.0.9:1");
ok("a longer item is one item", (await P.run(`${see} return [...row.querySelectorAll(".notes li")].at(-2).textContent`)) === "Długi punkt, który ma drugi wiersz");
await P.shot("u-notes", clip);
await send(P, { available: { ...news, version: "0.4.0", older: [{ ...news, version: "0.3.0" }] } }); await written(P, "0.4.0");
ok("a newer version changes an open description, with those skipped on the way", (await P.run(`${see} return [...row.querySelectorAll(".notes h3")].slice(0, 2).map((n) => n.textContent.slice(0, 12)).join()`)) === "Wersja 0.4.0,Wersja 0.3.0");
await send(P, { available: news }); await sleep(50); await click(P, "about");

// a button that has just changed does not install at once, and a double-click installs once
await send(P, {}); await send(P, { available: news }); await click(P, "renew"); await sleep(30);
ok("a click while the button changes does not install", (await calls(P, "update_install")) === 0);
await sleep(750); await P.run(`window.slow = { update_install: 200 }`); await click(P, "renew"); await click(P, "renew"); await sleep(30);
await send(P, { available: news, busy: { done: 0, total: 7e6 } }); await click(P, "renew"); await sleep(300);
ok("a double-click does not install twice", (await calls(P, "update_install")) === 1, await calls(P, "update_install"));
await send(P, { available: news, busy: { done: 3.01e6, total: 7e6 } });
{ const s = await now(P); ok("progress", s.status === "Pobieram… 43%" && s.button === null && !s.about && s.dot, s); }
await sleep(400); await P.shot("u-progress", clip);
await send(P, { available: news, busy: { done: 7e6, total: 7e6 } });
{ const s = await now(P); ok("after the download", s.status === "Uruchamiam nową wersję…", s); }
const trouble = "Dockyard nie może nic zmienić w swoim folderze. Przenieś go w inne miejsce i spróbuj jeszcze raz.";
await send(P, { available: news, trouble });
{ const s = await now(P); ok("trouble", s.fault === trouble && s.status === "Czeka wersja 0.2.0" && s.button === "Zaktualizuj" && s.enabled && !s.cut.length, s); }
await P.shot("u-trouble", clip);
await send(P, { trouble: "Brak połączenia z GitHubem. Spróbuj za chwilę." });
{ const s = await now(P); ok("after a failed check it does not promise the newest", s.status === "Masz wersję 0.1.0" && s.fault.startsWith("Brak połączenia") && !s.dot, s); }

await sleep(750); await P.run(`window.slow = { update_check: 150 }`); await click(P, "renew"); await sleep(50);
{ const s = await now(P); ok("a new try hides the previous trouble", s.status === "Sprawdzam…" && s.fault === null, s); }
await sleep(300);

// an answer from before the event comes after it
await P.run(`window.slow = { update_state: 300 }; minimise(); restore()`); await sleep(60);
await send(P, { available: news }); await sleep(500);
{ const s = await now(P); ok("an old answer does not undo a newer one", s.status === "Czeka wersja 0.2.0" && s.dot, s); }

const J = await open(state({ available: news }), "light");
await click(J, "about"); await sleep(50); await J.shot("u-l-new");
await send(J, { available: news, trouble }); await J.shot("u-l-trouble", clip);
await send(J, { available: news, busy: { done: 3.01e6, total: 7e6 } }); await sleep(400); await J.shot("u-l-progress", clip);
await send(J, {}); await sleep(50); await J.shot("u-l-none", clip);

// The first opening after an update.
const W = await open(state({ version: "0.1.0" }), "dark", { left_note: { section: 1, news: true } }); await sleep(100);
ok("after an update the Center opens on what has changed", await W.run(`${see} return tab.ariaCurrent === "page" && seen(row.querySelector(".notes")) && row.querySelector(".notes").innerText.includes("Masz wersję 0.1.0") && calls.some(([n, a]) => n === "leave_note" && a.note.news === false)`)); await W.shot("u-after");

const N = await open(null);
ok("no row without a state", (await now(N)).row === false);
console.log([...P.log, ...J.log, ...N.log, ...W.log].filter((l) => !l.includes("favicon"))); end();
