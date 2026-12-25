// Duże okno GitHuba i okienko: przyciski okna, przeciąganie za nagłówek i ruch ikon. Wszystkie dane są zmyślone.
import { look, sleep, end } from "./podglad.mjs";
const who = { login: "ktos", name: "Ktoś", avatar: "" }, firm = { login: "firma", name: "Firma", avatar: "" };
const when = new Date(Date.now() - 36e5).toISOString();
const repos = ["panel", "sklep", "strona"].map((name, i) => ({ name: "firma/" + name, owner: "firma", about: "Przykładowe repozytorium", url: "https://github.com/firma/" + name, private: true, archived: false, pushed: when, open: i, ci: ["good", "bad", null][i] }));
const changes = Array.from({ length: 14 }, (_, i) => ({ id: "x:" + i, kind: ["merged", "opened", "commit"][i % 3], repo: repos[i % 3].name, title: "Przykładowa zmiana numer " + (i + 1), number: i % 3 === 2 ? null : 40 + i, count: 1 + (i % 4), into: null, who: "ktos", when, url: "https://github.com/firma/panel" }));
const base = { github_state: { now: { me: who, owners: [who, firm], repos, changes }, trouble: null, unread: ["x:0"] }, github_repo: { branch: "main", ci: "good", pulls: [], changes: changes.slice(0, 3) }, popup_left: 0, looks: [] };
const ok = (name, good, extra = "") => console.log(good ? "ok  " : "ŹLE ", name, extra);

const b = await look("github.html", { ...base, github_place: null, github_maximized: false }, "github-window", 1280, 700);
await b.shot("g-okno");
const press = (k) => b.run(`document.querySelector('[data-button="${k}"]').click()`);
for (const k of ["minimize", "maximize", "close"]) await press(k);
ok("trzy przyciski wołają właściwe polecenia", (await b.run(`return calls.filter(([n]) => n === "github_button").map(([, a]) => a.button).join()`)) === "minimize,maximize,close");
ok("zwykły rozmiar", await b.run(`return document.querySelector('[data-button="maximize"]').title`) === "Powiększ na cały ekran");
ok("nagłówek chwyta, przyciski nie", JSON.stringify(await b.run(`const r = (n) => getComputedStyle(n).getPropertyValue("app-region") || getComputedStyle(n).getPropertyValue("-webkit-app-region"); return [r(document.querySelector("main > header")), r(document.getElementById("title")), r(document.getElementById("refresh")), r(document.querySelector('[data-button="close"]')), r(document.getElementById("content"))]`)), "");
console.log(await b.run(`const r = (n) => getComputedStyle(n).getPropertyValue("app-region") || getComputedStyle(n).getPropertyValue("-webkit-app-region"); return [r(document.querySelector("main > header")), r(document.getElementById("refresh")), r(document.querySelector('[data-button="close"]')), r(document.getElementById("content"))].join()`));
// ruch ikon pod prawdziwą myszą
for (const [id, part] of [["#refresh", "svg"], ["#visit", ".off"], ['[data-button="minimize"]', ".sink"], ['[data-button="maximize"]', ".grow"], ['[data-button="close"]', "svg"]]) {
  const [x, y] = await b.run(`const r = document.querySelector('${id}').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]`);
  await b.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }); await sleep(130);
  ok("rusza się " + id, await b.run(`return document.querySelector('${id} ${part}').getAnimations().length > 0`));
}
await b.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 600, y: 400 });
const c = await look("github.html", { ...base, github_place: null, github_maximized: true }, "github-window", 1280, 700, "light");
ok("na cały ekran", await c.run(`return document.querySelector('[data-button="maximize"]').title`) === "Przywróć rozmiar"); await c.shot("g-okno-j", { x: 640, y: 0, width: 640, height: 110, scale: 1.6 });
const a = await look("github.html", { ...base, current_popup: "github" }, "github", 1016, 720);
await a.shot("g-okienko", { x: 520, y: 0, width: 496, height: 110, scale: 2 });
ok("w okienku nie ma przycisków okna", await a.run(`return !document.getElementById("frame").offsetWidth && document.getElementById("enlarge").offsetWidth === 34`));
{ const [x, y] = await a.run(`const r = document.getElementById("enlarge").getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]`); await a.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }); await sleep(130); ok("rusza się #enlarge", await a.run(`return document.querySelector("#enlarge .up").getAnimations().length > 0`)); }
console.log([...a.log, ...b.log, ...c.log].filter((l) => !l.includes("favicon"))); end();
