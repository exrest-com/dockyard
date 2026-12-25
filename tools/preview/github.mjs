// The large GitHub window and the pop-up: window buttons, dragging by the header and moving icons. All data is made up.
import { look, sleep, end } from "./preview.mjs";
const who = { login: "someone", name: "Someone", avatar: "" }, firm = { login: "acme", name: "Acme", avatar: "" };
const when = new Date(Date.now() - 36e5).toISOString();
const repos = ["panel", "shop", "site"].map((name, i) => ({ name: "acme/" + name, owner: "acme", about: "A sample repository", url: "https://github.com/acme/" + name, private: true, archived: false, pushed: when, open: i, ci: ["good", "bad", null][i] }));
const changes = Array.from({ length: 14 }, (_, i) => ({ id: "x:" + i, kind: ["merged", "opened", "commit"][i % 3], repo: repos[i % 3].name, title: "Sample change number " + (i + 1), number: i % 3 === 2 ? null : 40 + i, count: 1 + (i % 4), into: null, who: "someone", when, url: "https://github.com/acme/panel" }));
const base = { github_state: { now: { me: who, owners: [who, firm], repos, changes }, trouble: null, unread: ["x:0"] }, github_repo: { branch: "main", ci: "good", pulls: [], changes: changes.slice(0, 3) }, popup_left: 0, looks: [] };
const ok = (name, good, extra = "") => console.log(good ? "ok  " : "BAD ", name, extra);

const b = await look("github.html", { ...base, github_place: null, github_maximized: false }, "github-window", 1280, 700);
await b.shot("g-window");
const press = (k) => b.run(`document.querySelector('[data-button="${k}"]').click()`);
for (const k of ["minimize", "maximize", "close"]) await press(k);
ok("the three buttons call the right commands", (await b.run(`return calls.filter(([n]) => n === "github_button").map(([, a]) => a.button).join()`)) === "minimize,maximize,close");
ok("normal size", await b.run(`return document.querySelector('[data-button="maximize"]').title`) === "Powiększ na cały ekran");
ok("the header drags, the buttons do not", JSON.stringify(await b.run(`const r = (n) => getComputedStyle(n).getPropertyValue("app-region") || getComputedStyle(n).getPropertyValue("-webkit-app-region"); return [r(document.querySelector("main > header")), r(document.getElementById("title")), r(document.getElementById("refresh")), r(document.querySelector('[data-button="close"]')), r(document.getElementById("content"))]`)), "");
console.log(await b.run(`const r = (n) => getComputedStyle(n).getPropertyValue("app-region") || getComputedStyle(n).getPropertyValue("-webkit-app-region"); return [r(document.querySelector("main > header")), r(document.getElementById("refresh")), r(document.querySelector('[data-button="close"]')), r(document.getElementById("content"))].join()`));
// icons moving under a real mouse
for (const [id, part] of [["#refresh", "svg"], ["#visit", ".off"], ['[data-button="minimize"]', ".sink"], ['[data-button="maximize"]', ".grow"], ['[data-button="close"]', "svg"]]) {
  const [x, y] = await b.run(`const r = document.querySelector('${id}').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]`);
  await b.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }); await sleep(130);
  ok("moves: " + id, await b.run(`return document.querySelector('${id} ${part}').getAnimations().length > 0`));
}
await b.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 600, y: 400 });
const c = await look("github.html", { ...base, github_place: null, github_maximized: true }, "github-window", 1280, 700, "light");
ok("full screen", await c.run(`return document.querySelector('[data-button="maximize"]').title`) === "Przywróć rozmiar"); await c.shot("g-window-l", { x: 640, y: 0, width: 640, height: 110, scale: 1.6 });
const a = await look("github.html", { ...base, current_popup: "github" }, "github", 1016, 720);
await a.shot("g-popup", { x: 520, y: 0, width: 496, height: 110, scale: 2 });
ok("no window buttons in the pop-up", await a.run(`return !document.getElementById("frame").offsetWidth && document.getElementById("enlarge").offsetWidth === 34`));
{ const [x, y] = await a.run(`const r = document.getElementById("enlarge").getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]`); await a.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }); await sleep(130); ok("moves: #enlarge", await a.run(`return document.querySelector("#enlarge .up").getAnimations().length > 0`)); }
console.log([...a.log, ...b.log, ...c.log].filter((l) => !l.includes("favicon"))); end();
