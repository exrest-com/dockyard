// The Start menu (ui/start.*): it opens at once, and news that come a moment later change only what is different.
// Before, any news built every tile again, so the often used programs came in twice.
import { look, end, sleep } from "./preview.mjs"; import { all } from "./computer.mjs";
let bad = 0;
const ok = (name, good, extra = "") => { if (!good) bad++; console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(extra)); };
const mark = (c) => "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="${c}"/></svg>`);
const app = (name, used = 0) => ({ name, target: `C:\\${name}.exe`, used });
const apps = [app("Discord", 90), app("Przeglądarka", 80), app("Terminal", 70), app("Notatnik", 60), app("Kalkulator", 50), app("Aparat"), app("Mapy"), app("Zegar")];
const files = [{ name: "umowa.pdf", target: "C:\\umowa.pdf", place: "Dokumenty" }, { name: "zdjęcie.png", target: "C:\\zdjęcie.png", place: "Obrazy" }];
const P = await look("start.html", { current_popup: "", popup_corner: [0, 0], list_apps: apps, recent_files: files, agent_state: { problem: null }, center_state: all, user: { name: "Ania", picture: null }, icon: mark("#5865f2"), find_files: [] }, "start", 640, 720);
await P.run(`window.wait = (ms) => new Promise((r) => setTimeout(r, ms)); window.tiles = () => [...document.querySelectorAll(".tiles .entry")]; window.names = () => tiles().map((n) => n.textContent.trim());
  window.came = []; addEventListener("animationstart", (e) => e.animationName === "arrive" && came.push(e.target.textContent.trim()), true);
  window.swapped = 0; new MutationObserver((all) => all.forEach((m) => m.target.closest?.(".tiles .entry") && (swapped += m.addedNodes.length))).observe(document.getElementById("content"), { childList: true, subtree: true });
  window.opened = async () => { came.length = 0; swapped = 0; fire("open", "start"); await wait(1100); }`);
await sleep(400);
await P.run("await opened()"); await P.shot("start");
const first = await P.run("return { names: names(), came, icons: document.querySelectorAll('.tiles img').length }");
ok("the often used programs come in once, in their order", first.names.join() === "Discord,Przeglądarka,Terminal,Notatnik,Kalkulator" && [...first.came].sort().join() === [...first.names].sort().join() && first.icons === 5, first);

/** Opens it while the program answers late with something new, as after starting a program or saving a file. */
const late = (change) => P.run(`fire("close"); await wait(150); slow = { recent_files: 200 }; const list = await window.__TAURI__.core.invoke("list_apps"), files = await window.__TAURI__.core.invoke("recent_files"); ${change}; const before = tiles(); await opened(); slow = {}; return { names: names(), came: [...came], swapped, same: before.filter((n) => tiles().includes(n)).length, files: document.querySelectorAll(".columns .entry").length, icons: document.querySelectorAll(".tiles img").length, letters: document.querySelectorAll(".tiles .letter").length }`);
const file = await late(`files.unshift({ name: "nowy.txt", target: "C:\\\\nowy.txt", place: "Pulpit" })`);
ok("a new recent file does not bring the tiles in again", file.came.length === 5 && file.same === 5 && file.swapped === 0 && file.icons === 5, file);
const moved = await late(`list.find((a) => a.name === "Terminal").used = 999; list.find((a) => a.name === "Mapy").used = 65`);
ok("a changed order moves tiles, and only a new one comes in", moved.names.join() === "Terminal,Discord,Przeglądarka,Mapy,Notatnik,Kalkulator" && moved.came.filter((n) => n !== "Mapy").length <= 5 && new Set(moved.came).size === moved.came.length && moved.same === 5 && moved.icons === 6, moved);
const gone = await late(`list.splice(list.findIndex((a) => a.name === "Discord"), 1)`);
ok("a program that is gone leaves", !gone.names.includes("Discord") && gone.names.length === 5 && gone.same === 5, gone);
const quick = await P.run(`fire("close"); await wait(50); fire("open", "start"); await wait(300); fire("close"); await wait(50); came.length = 0; fire("open", "start"); await wait(700); return { came: came.length, fresh: document.body.classList.contains("fresh") }`);
ok("closed and opened at once it comes in whole", quick.came === 5 && quick.fresh, quick);

// Searching keeps working on the same list.
const typed = await P.run(`const s = document.getElementById("search"); s.value = "zeg"; s.dispatchEvent(new Event("input")); await wait(250); const found = document.querySelector("#content .entry.current .name")?.textContent; dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })); await wait(50); return { found, home: names().length, value: s.value }`);
ok("typing finds a program, Escape brings the tiles back", typed.found === "Zegar" && typed.home === 5 && typed.value === "", typed);
const run = await P.run(`tiles()[0].click(); return calls.filter(([n]) => n === "open_from_popup").at(-1)[1].target`);
ok("a click opens the program", run === "C:\\Terminal.exe", run);
const centre = await P.run(`document.querySelector('[data-open="dockyard:center"]').click(); return calls.filter(([n]) => n === "open_from_popup").at(-1)[1].target`);
ok("and the button in the side panel Dockyard Center", centre === "dockyard:center", centre);
console.log(P.log.filter((l) => !l.includes("favicon")));
if (bad) process.exitCode = 1;
end();
