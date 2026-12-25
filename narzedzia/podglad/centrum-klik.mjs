// Klikanie po Centrum: przeciąganie i klawisze na krzywej, zapis po błędzie, wolne odpowiedzi, zamykanie na dwa kliknięcia.
import { look, end } from "./podglad.mjs"; import { all, answers } from "./komputer.mjs";
const P = await look("center.html", answers(all), "center", 1096, 630, "dark");

const nap = (ms) => new Promise((r) => setTimeout(r, ms));
const mouse = (type, x, y) => P.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
const n = (k) => `calls.filter(([x]) => x === "${k}").length`;
const sets = () => P.run(`return calls.filter(([x]) => x === "curve_set").map(([, a]) => JSON.stringify(a.points))`);
const T = (i) => P.run(`document.querySelectorAll(".section")[${i}].click(); await new Promise((r) => setTimeout(r, 350))`);
const at = (i) => P.run(`const r = document.querySelectorAll(".points g")[${i}].querySelector("circle").getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]`);
console.log("odczyty przed wejściem w Temperatury", await P.run(`return ${n("load_state")}`));
await T(1); console.log("po wejściu", await P.run(`return ${n("load_state")}`));
const [x, y] = await at(2);
await mouse("mousePressed", x, y); for (let i = 1; i <= 8; i++) await mouse("mouseMoved", x + i * 5, y - i * 20); await P.shot("w-drag");
console.log("w trakcie zapisów", (await sets()).length); await mouse("mouseReleased", x + 40, y - 160); await nap(150); console.log("podniesiony", (await sets()).at(-1));
const [a, b] = await at(3); await mouse("mousePressed", a, b); await mouse("mouseMoved", a - 400, 900); await mouse("mouseMoved", a, b); await mouse("mouseReleased", a, b); await nap(150); console.log("w dół i z powrotem", (await sets()).at(-1));
const [c, d] = await at(3); await mouse("mousePressed", c, d); await mouse("mouseReleased", c, d); await nap(150); console.log("samo kliknięcie nie zapisuje", (await sets()).length);
await P.run(`document.querySelectorAll(".points g")[0].focus()`); for (const key of ["ArrowUp", "ArrowUp", "ArrowRight"]) await P.send("Input.dispatchKeyEvent", { type: "keyDown", key, code: key }); await nap(600); console.log("klawisze: jeden zapis", (await sets()).length, (await sets()).at(-1), await P.run(`return document.activeElement.getAttribute("aria-valuetext")`));
await P.run(`window.failing = true; document.querySelector(".quiet").click(); await new Promise((r) => setTimeout(r, 200))`); console.log("błąd:", await P.run(`return document.querySelector("#note").textContent`)); await P.shot("w-blad");
await P.run(`window.failing = false; document.querySelector(".quiet").click(); await new Promise((r) => setTimeout(r, 200))`); console.log("po poprawce:", JSON.stringify(await P.run(`return [document.querySelector("#note").textContent, document.querySelector(".reading:last-child b").textContent]`)), (await sets()).at(-1));
const r1 = await P.run(`return ${n("load_state")}`); await nap(2300); const r2 = await P.run(`fire("close"); return ${n("load_state")}`); await nap(4300); const r3 = await P.run(`return ${n("load_state")}`); await P.run(`fire("open", "center")`); await nap(200); const r4 = await P.run(`return ${n("load_state")}`); await T(0); await nap(2300); console.log("odczyty: otwarte, zamknięte, znów, inny dział", r1, r2, r3, r4, await P.run(`return ${n("load_state")}`));
console.log("klik", JSON.stringify(await P.run(`const nap = (ms) => new Promise(r => setTimeout(r, ms)), n = (k) => calls.filter(([x]) => x === k).length, T = document.querySelectorAll(".section"), named = (t) => [...document.querySelectorAll("#page .card")].find((c) => c.querySelector("b").textContent === t);
 document.querySelector('.bit[data-part="music"]').click(); const m = named("Muzyka").querySelector("input").checked; document.querySelector(".extra").click(); named("Pasek").querySelector("input").click(); await nap(500); named("Pogoda").dispatchEvent(new PointerEvent("pointerenter")); const cap = document.querySelector("#caption").textContent;
 T[2].click(); await nap(50); named("Asystent").querySelector(".extra").click(); document.querySelector(".group .quiet").click(); named("Nazwa miejscowości").querySelector("input").click(); named("Inne aplikacje").querySelector("input").click(); const s = document.querySelector("select"); s.value = "edge"; s.dispatchEvent(new Event("change")); await nap(100);
 const quit = named("Zamknij Dockyard"); quit.click(); quit.click(); const a = n("quit"); T[0].click(); T[2].click(); await nap(750); quit.click(); const b = n("quit"); await nap(750); quit.click();
 return { m, cap, quit: [a, b, n("quit")], reszta: calls.filter(([x]) => ["center_set", "open_popup", "place_settings", "assistant_settings", "show_place", "music_others", "music_place"].includes(x)).map(([x, a]) => x + " " + JSON.stringify(a ?? "")) }`)));
{ // bez internetu i ze spóźnioną odpowiedzią
 const a = answers(all); a.weather = null; const Q = await look("center.html", a, "center", 1096, 630); await Q.run(`document.querySelectorAll(".section")[2].click()`);
 const see = `const c = (t) => [...document.querySelectorAll("#page .card")].find((n) => n.querySelector("b").textContent === t); return [c("Miejscowość").querySelector("small").textContent, c("Nazwa miejscowości").querySelector("input").checked, c("Nazwa miejscowości").querySelector("input").disabled, c("Inne aplikacje").querySelector("input").checked, c("YouTube Music").hidden]`;
 console.log("bez internetu", JSON.stringify(await Q.run(see)));
 await Q.run(`window.slow = { music_state: 300 }; fire("close"); fire("open", "center"); await new Promise((r) => setTimeout(r, 100)); [...document.querySelectorAll("#page .card")].find((n) => n.querySelector("b").textContent === "Inne aplikacje").querySelector("input").click();`);
 await nap(230); const mid = await Q.run(see); await nap(400); console.log("stara odpowiedź nie cofa wyboru", mid[3], (await Q.run(see))[3]);
 // klawisz, a zaraz potem chwycenie bez ruchu: jeden zapis nowej krzywej
 await Q.run(`document.querySelectorAll(".section")[1].click(); await new Promise((r) => setTimeout(r, 350)); document.querySelectorAll(".points g")[0].focus()`); await Q.send("Input.dispatchKeyEvent", { type: "keyDown", key: "ArrowUp", code: "ArrowUp" });
 const [gx, gy] = await Q.run(`const r = document.querySelectorAll(".points g")[1].querySelector("circle").getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]`);
 await Q.send("Input.dispatchMouseEvent", { type: "mousePressed", x: gx, y: gy, button: "left", buttons: 1, clickCount: 1 }); await nap(550); const during = await Q.run(`return calls.filter(([x]) => x === "curve_set").length`); await Q.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: gx, y: gy, button: "left", buttons: 0, clickCount: 1 }); await nap(150);
 console.log("klawisz i chwyt: w trakcie", during, "po", JSON.stringify(await Q.run(`return calls.filter(([x]) => x === "curve_set").map(([, a]) => a.points[0])`)));
 await Q.run(`document.querySelectorAll(".points g")[0].focus()`); await Q.send("Input.dispatchKeyEvent", { type: "keyDown", key: "ArrowUp", code: "ArrowUp" }); await Q.run(`fire("close")`); await nap(60); console.log("zamknięcie zapisuje od razu", await Q.run(`return calls.filter(([x]) => x === "curve_set").length`));
 console.log(Q.log.filter((l) => !l.includes("favicon"))); }
console.log(P.log.filter((l) => !l.includes("favicon")));
end();
