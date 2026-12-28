// Screenshots of the seven sections of Dockyard Center, dark (c-0..6) and light (c-l0..6). "menu" and "cut" should be empty and "scroll" zero.
import { end } from "./preview.mjs"; import { all, centre } from "./computer.mjs";
const P = await centre();
const cut = `return { menu: [...document.querySelectorAll(".section span")].filter((n) => n.scrollWidth > n.clientWidth).map((n) => n.textContent), scroll: document.querySelector("#page").scrollHeight - document.querySelector("#page").clientHeight, cut: [...document.querySelectorAll("#page :is(.card, .reading, .style, .folder, .knob) :is(b, small, span)")].filter((n) => n.scrollWidth > n.clientWidth + 1 || (!n.children.length && n.offsetHeight > 36)).map((n) => n.textContent), names: [...document.querySelectorAll("#page .card b")].map((n) => n.textContent) }`;
for (let i = 0; i < 7; i++) { await P.run(`document.querySelectorAll(".section")[${i}].click(); await new Promise(r => setTimeout(r, 500))`); await P.shot("c-" + i); console.log(i, JSON.stringify(await P.run(cut))); }
console.log(P.log.filter((l) => !l.includes("favicon")));
const J = await centre(undefined, { scheme: "light", parts: { ...all, preview: false, github: false } }); await J.run(`await new Promise(r => setTimeout(r, 400))`); 
for (let i = 0; i < 7; i++) { await J.run(`document.querySelectorAll(".section")[${i}].click(); await new Promise(r => setTimeout(r, 500))`); await J.shot("c-l" + i); }
end();
