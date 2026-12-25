// Clicking around Dockyard Center: dragging and keys on the curve, saving after an error, slow answers, quitting with two clicks.
import { end } from "./preview.mjs"; import { centre } from "./computer.mjs";
const P = await centre();

const nap = (ms) => new Promise((r) => setTimeout(r, ms));
const mouse = (type, x, y) => P.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
const n = (k) => `calls.filter(([x]) => x === "${k}").length`;
const sets = () => P.run(`return calls.filter(([x]) => x === "fans_rule").map(([, a]) => JSON.stringify(a.points))`);
const T = (i) => P.run(`document.querySelectorAll(".section")[${i}].click(); await new Promise((r) => setTimeout(r, 350))`);
const at = (i) => P.run(`const r = document.querySelectorAll(".points g")[${i}].querySelector("circle").getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]`);
console.log("readings before opening Fans", await P.run(`return ${n("load_state")}`));
await T(3); console.log("after opening", await P.run(`return ${n("load_state")}`));
const [x, y] = await at(2);
await mouse("mousePressed", x, y); for (let i = 1; i <= 8; i++) await mouse("mouseMoved", x + i * 5, y - i * 20); await P.shot("cc-drag");
console.log("saves while dragging", (await sets()).length); await mouse("mouseReleased", x + 40, y - 160); await nap(150); console.log("raised", (await sets()).at(-1));
const [a, b] = await at(3); await mouse("mousePressed", a, b); await mouse("mouseMoved", a - 400, 900); await mouse("mouseMoved", a, b); await mouse("mouseReleased", a, b); await nap(150); console.log("down and back", (await sets()).at(-1));
const [c, d] = await at(3); await mouse("mousePressed", c, d); await mouse("mouseReleased", c, d); await nap(150); console.log("a click alone does not save", (await sets()).length);
await P.run(`document.querySelectorAll(".points g")[0].focus()`); for (const key of ["ArrowUp", "ArrowUp", "ArrowRight"]) await P.send("Input.dispatchKeyEvent", { type: "keyDown", key, code: key }); await nap(600); console.log("keys: one save", (await sets()).length, (await sets()).at(-1), await P.run(`return document.activeElement.getAttribute("aria-valuetext")`));
await P.run(`window.failing = true; document.querySelector(".title > .quiet").click(); await new Promise((r) => setTimeout(r, 200))`); console.log("error:", await P.run(`return document.querySelector("#note").textContent`)); await P.shot("cc-error");
await P.run(`window.failing = false; document.querySelector(".title > .quiet").click(); await new Promise((r) => setTimeout(r, 200))`); console.log("after the fix:", JSON.stringify(await P.run(`return [document.querySelector("#note").textContent, document.querySelector(".reading:last-child b").textContent]`)), (await sets()).at(-1));
const r1 = await P.run(`return ${n("load_state")}`); await nap(2300); const r2 = await P.run(`fire("close"); return ${n("load_state")}`); await nap(4300); const r3 = await P.run(`return ${n("load_state")}`); await P.run(`fire("open", "center")`); await nap(200); const r4 = await P.run(`return ${n("load_state")}`); await T(1); await nap(2300); console.log("readings: open, closed, again, another section", r1, r2, r3, r4, await P.run(`return ${n("load_state")}`));
console.log("clicks", JSON.stringify(await P.run(`const nap = (ms) => new Promise(r => setTimeout(r, ms)), n = (k) => calls.filter(([x]) => x === k).length, T = document.querySelectorAll(".section"), named = (t) => [...document.querySelectorAll("#page .card")].find((c) => c.querySelector("b").textContent === t);
 T[1].click(); await nap(50); document.querySelector(".extra").click(); named("Pasek").querySelector("input").click(); await nap(500); T[2].click(); await nap(50); document.querySelector('.bit[data-part="music"]').click(); const m = named("Muzyka").querySelector("input").checked; named("Pogoda").dispatchEvent(new PointerEvent("pointerenter")); const cap = document.querySelector("#caption").textContent;
 document.querySelector(".group .quiet").click(); named("Nazwa miejscowości").querySelector("input").click(); named("Inne aplikacje").querySelector("input").click(); const s = document.querySelector("select"); s.value = "edge"; s.dispatchEvent(new Event("change")); await nap(100);
 T[4].click(); await nap(50); named("Asystent").querySelector(".extra").click(); const quit = named("Zamknij Dockyard"); quit.click(); quit.click(); const a = n("quit"); T[1].click(); T[4].click(); await nap(750); quit.click(); const b = n("quit"); await nap(750); quit.click();
 return { m, cap, quit: [a, b, n("quit")], rest: calls.filter(([x]) => ["center_set", "open_popup", "place_settings", "assistant_settings", "show_place", "music_others", "music_place"].includes(x)).map(([x, a]) => x + " " + JSON.stringify(a ?? "")) }`)));
{ // without the internet and with a late answer
 const Q = await centre(undefined, { more: { weather: null } }); await Q.run(`document.querySelectorAll(".section")[2].click()`);
 const see = `const c = (t) => [...document.querySelectorAll("#page .card")].find((n) => n.querySelector("b").textContent === t); return [c("Miejscowość").querySelector("small").textContent, c("Nazwa miejscowości").querySelector("input").checked, c("Nazwa miejscowości").querySelector("input").disabled, c("Inne aplikacje").querySelector("input").checked, c("YouTube Music").hidden]`;
 console.log("without the internet", JSON.stringify(await Q.run(see)));
 await Q.run(`window.slow = { music_state: 300 }; fire("close"); fire("open", "center"); await new Promise((r) => setTimeout(r, 100)); [...document.querySelectorAll("#page .card")].find((n) => n.querySelector("b").textContent === "Inne aplikacje").querySelector("input").click();`);
 await nap(230); const mid = await Q.run(see); await nap(400); console.log("an old answer does not undo the choice", mid[3], (await Q.run(see))[3]);
 // a key and right after it a grab without moving: the new curve is saved once
 await Q.run(`document.querySelectorAll(".section")[3].click(); await new Promise((r) => setTimeout(r, 350)); document.querySelectorAll(".points g")[0].focus()`); await Q.send("Input.dispatchKeyEvent", { type: "keyDown", key: "ArrowUp", code: "ArrowUp" });
 const [gx, gy] = await Q.run(`const r = document.querySelectorAll(".points g")[1].querySelector("circle").getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]`);
 await Q.send("Input.dispatchMouseEvent", { type: "mousePressed", x: gx, y: gy, button: "left", buttons: 1, clickCount: 1 }); await nap(550); const during = await Q.run(`return calls.filter(([x]) => x === "fans_rule").length`); await Q.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: gx, y: gy, button: "left", buttons: 0, clickCount: 1 }); await nap(150);
 console.log("key and grab: during", during, "after", JSON.stringify(await Q.run(`return calls.filter(([x]) => x === "fans_rule").map(([, a]) => a.points[0])`)));
 await Q.run(`document.querySelectorAll(".points g")[0].focus()`); await Q.send("Input.dispatchKeyEvent", { type: "keyDown", key: "ArrowUp", code: "ArrowUp" }); await Q.run(`fire("close")`); await nap(60); console.log("closing saves at once", await Q.run(`return calls.filter(([x]) => x === "fans_rule").length`));
 console.log(Q.log.filter((l) => !l.includes("favicon"))); }
console.log(P.log.filter((l) => !l.includes("favicon")));
end();
