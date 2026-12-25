// Aktualizacja w Centrum: brak nowej wersji, nowa, opis, postęp, kłopot, dwuklik i spóźnione odpowiedzi. Wszystkie dane są zmyślone.
import { look, sleep, end } from "./podglad.mjs"; import { all, answers } from "./komputer.mjs";
const ok = (name, good, extra = "") => console.log(good ? "ok  " : "ŹLE ", name, good ? "" : JSON.stringify(extra));
const state = (more = {}) => ({ version: "0.1.0", available: null, checked: true, busy: null, trouble: null, ...more });
const news = { version: "0.2.0", when: "2026-12-25T10:00:00Z", notes: "- Wentylatory z własną krzywą\n- <img src=x onerror=\"window.zlo = 1\"> <b>pogrubienie</b> zostaje tekstem\n- Aktualizacje z Centrum" };
const see = `const row = [...document.querySelectorAll("#page .card")].find((c) => c.querySelector("b").textContent === "Aktualizacja"); const [about, renew] = row.querySelectorAll(".act"); const seen = (n) => n.offsetHeight > 0;
 const text = (s) => { const n = row.querySelector(s); return seen(n) ? n.innerText : null; };
 const tab = document.querySelectorAll(".section")[document.querySelectorAll(".section").length - 1];`;
const now = (page) => page.run(`${see} return { row: seen(row), stan: row.querySelector("span small").textContent, przycisk: seen(renew) ? renew.textContent : null, można: !renew.disabled, opis: seen(about), notatki: text(".notes"), kłopot: text(".fault"), kropka: tab.classList.contains("news"), ucięte: [...row.querySelectorAll("b, span small, .act")].filter((n) => seen(n) && (n.scrollWidth > n.clientWidth + 1 || n.offsetHeight > 31)).map((n) => n.textContent) }`);
const calls = (page, name) => page.run(`return calls.filter(([x]) => x === "${name}").length`);
const click = (page, what) => page.run(`${see} ${what}.click()`);
const send = (page, more) => page.run(`fire("update", ${JSON.stringify(state(more))})`);
const clip = { x: 226, y: 0, width: 440, height: 480, scale: 1.6 };
async function open(first, scheme) {
  const page = await look("center.html", { ...answers(all), update_state: first }, "center", 1096, 630, scheme);
  await page.run(`const s = document.querySelectorAll(".section"); s[s.length - 1].click(); await new Promise((r) => setTimeout(r, 400))`);
  return page;
}

const P = await open(state());
{ const s = await now(P); ok("nie ma nowej", s.stan === "Masz najnowszą wersję 0.1.0" && s.przycisk === "Sprawdź" && !s.opis && !s.kłopot && !s.kropka && !s.ucięte.length, s); }
await P.shot("a-brak");
await sleep(750);
await P.run(`window.slow = { update_check: 250 }`); await click(P, "renew"); await click(P, "renew"); await sleep(60);
{ const s = await now(P); ok("sprawdza", s.stan === "Sprawdzam…" && !s.można, s); }
await send(P, { available: news }); await P.run(`window.slow = {}`); await sleep(400);
ok("dwuklik pyta raz", (await calls(P, "update_check")) === 1);
{ const s = await now(P); ok("jest nowa", s.stan === "Czeka wersja 0.2.0" && s.przycisk === "Zaktualizuj" && s.można && s.opis && s.kropka && s.notatki === null && !s.ucięte.length, s); }
await P.shot("a-nowa"); await P.shot("a-nowa-okno");
await click(P, "about"); await sleep(50);
{ const s = await now(P); ok("notatki są zwykłym tekstem", s.notatki.includes("<b>pogrubienie</b>") && s.notatki.includes("25 grudnia 2026") && (await P.run(`${see} return !row.querySelector(".notes *") && !window.zlo`)), s.notatki); }
await P.shot("a-notatki", clip); await click(P, "about");

// świeżo zmieniony przycisk nie instaluje od razu, a dwuklik instaluje raz
await send(P, {}); await send(P, { available: news }); await click(P, "renew"); await sleep(30);
ok("klik w chwili zmiany przycisku nie instaluje", (await calls(P, "update_install")) === 0);
await sleep(750); await P.run(`window.slow = { update_install: 200 }`); await click(P, "renew"); await click(P, "renew"); await sleep(30);
await send(P, { available: news, busy: { done: 0, total: 7e6 } }); await click(P, "renew"); await sleep(300);
ok("dwuklik nie instaluje dwa razy", (await calls(P, "update_install")) === 1, await calls(P, "update_install"));
await send(P, { available: news, busy: { done: 3.01e6, total: 7e6 } });
{ const s = await now(P); ok("postęp", s.stan === "Pobieram… 43%" && s.przycisk === null && !s.opis && s.kropka, s); }
await sleep(400); await P.shot("a-postep", clip);
await send(P, { available: news, busy: { done: 7e6, total: 7e6 } });
{ const s = await now(P); ok("po pobraniu", s.stan === "Uruchamiam nową wersję…", s); }
const trouble = "Dockyard nie może nic zmienić w swoim folderze. Przenieś go w inne miejsce i spróbuj jeszcze raz.";
await send(P, { available: news, trouble });
{ const s = await now(P); ok("kłopot", s.kłopot === trouble && s.stan === "Czeka wersja 0.2.0" && s.przycisk === "Zaktualizuj" && s.można && !s.ucięte.length, s); }
await P.shot("a-klopot", clip);
await send(P, { trouble: "Brak połączenia z GitHubem. Spróbuj za chwilę." });
{ const s = await now(P); ok("po nieudanym sprawdzeniu nie obiecuje, że najnowsza", s.stan === "Masz wersję 0.1.0" && s.kłopot.startsWith("Brak połączenia") && !s.kropka, s); }

await sleep(750); await P.run(`window.slow = { update_check: 150 }`); await click(P, "renew"); await sleep(50);
{ const s = await now(P); ok("nowa próba chowa poprzedni kłopot", s.stan === "Sprawdzam…" && s.kłopot === null, s); }
await sleep(300);

// odpowiedź sprzed zdarzenia przychodzi po nim
await P.run(`window.slow = { update_state: 300 }; fire("close"); fire("open", "center")`); await sleep(60);
await send(P, { available: news }); await sleep(500);
{ const s = await now(P); ok("stara odpowiedź nie cofa nowszej", s.stan === "Czeka wersja 0.2.0" && s.kropka, s); }

const J = await open(state({ available: news }), "light");
await click(J, "about"); await sleep(50); await J.shot("a-j-nowa");
await send(J, { available: news, trouble }); await J.shot("a-j-klopot", clip);
await send(J, { available: news, busy: { done: 3.01e6, total: 7e6 } }); await sleep(400); await J.shot("a-j-postep", clip);
await send(J, {}); await sleep(50); await J.shot("a-j-brak", clip);

const N = await open(null);
ok("bez stanu nie ma wiersza", (await now(N)).row === false);
console.log([...P.log, ...J.log, ...N.log].filter((l) => !l.includes("favicon"))); end();
