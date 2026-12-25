// Zrzuty trzech działów Centrum, ciemne (w-0..2) i jasne (w-j0..2). „menu” i „ucięte” mają być puste, a „scroll” zerowy.
import { look, end } from "./podglad.mjs"; import { all, answers } from "./komputer.mjs";
const P = await look("center.html", answers(all), "center", 1096, 630, "dark");
const cut = `return { menu: [...document.querySelectorAll(".section :is(b, small)")].filter((n) => n.scrollWidth > n.clientWidth).map((n) => n.textContent), scroll: document.querySelector("#page").scrollHeight - document.querySelector("#page").clientHeight, ucięte: [...document.querySelectorAll("#page :is(.card, .reading) :is(b, small, span)")].filter((n) => n.scrollWidth > n.clientWidth + 1 || (!n.children.length && n.offsetHeight > 36)).map((n) => n.textContent), nazwy: [...document.querySelectorAll("#page .card b")].map((n) => n.textContent) }`;
for (let i = 0; i < 3; i++) { await P.run(`document.querySelectorAll(".section")[${i}].click(); await new Promise(r => setTimeout(r, 500))`); await P.shot("w-" + i); console.log(i, JSON.stringify(await P.run(cut))); }
console.log(P.log.filter((l) => !l.includes("favicon")));
const J = await look("center.html", answers({ ...all, preview: false, github: false }), "center", 1096, 630, "light"); await J.run(`await new Promise(r => setTimeout(r, 400))`); 
for (let i = 0; i < 3; i++) { await J.run(`document.querySelectorAll(".section")[${i}].click(); await new Promise(r => setTimeout(r, 500))`); await J.shot("w-j" + i); }
end();
