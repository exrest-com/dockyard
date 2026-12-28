// Our own tooltips: in a page (ui/tips.js) and in the small window for the bar, the shelf and the dock (ui/tip.html).
// The pointer is a real mouse event sent to the page. What Windows would show cannot be seen here, but it shows only what is in `title`.
import { look, sleep, end } from "./preview.mjs"; import { limitsOf, usageOf } from "./computer.mjs";
const ok = (name, good, extra = "") => console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(extra)); const logs = [];
const PORT = process.env.PREVIEW_PORT ?? 9555, limits = limitsOf([{ id: "claude", name: "Claude", usage: usageOf({ used: 40, resets: null }, { used: 20, resets: null }) }]);
const parts = `const tip = document.querySelector(".tipbox"), box = (n) => { const r = n.getBoundingClientRect(); return { x: r.x, y: r.y, right: r.right, bottom: r.bottom, width: r.width, height: r.height }; }; const now = () => ({ open: Boolean(tip?.matches(":popover-open")), text: tip?.innerText, tip: tip && box(tip), card: box(document.body), asked: calls.filter(([n]) => n === "tip_show").map(([, a]) => a), hidden: calls.filter(([n]) => n === "tip_hide").length });`;
async function open(file, label, w, h, answers = {}, scheme = "dark") {
  const page = await look("theme.css", { limits_state: limits, install_state: [], current_popup: label, popup_corner: [300, 0], ...answers }, label, w, h, scheme);
  await page.send("Emulation.setFocusEmulationEnabled", { enabled: true });
  await page.go(`http://127.0.0.1:${PORT}/${file}`, 500);
  const move = async (what, wait = 520) => { const at = typeof what === "string" ? await page.run(`const r = document.querySelector(${JSON.stringify(what)}).getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }`) : what; await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", ...at }); await sleep(wait); return at; };
  return { ...page, run: (code) => page.run(parts + code), move, press: (at) => page.send("Input.dispatchMouseEvent", { type: "mousePressed", button: "left", buttons: 1, clickCount: 1, ...at }).then(() => page.send("Input.dispatchMouseEvent", { type: "mouseReleased", button: "left", clickCount: 1, ...at })) };
}
const done = async (page) => { logs.push(...page.log); await page.close(); };

/* ---- in a page ---- */
for (const scheme of ["dark", "light"]) {
  const page = await open("limits.html", "limits", 380, 420, {}, scheme);
  await page.run(`const add = (id, html, style) => { const n = document.createElement("div"); n.innerHTML = html; const one = n.firstElementChild; one.id = id; one.style.cssText = "position:fixed;width:26px;height:26px;background:var(--raised);" + style; document.body.append(one); return one; };
    add("lone", '<button aria-label="Sama ikona"><svg viewBox="0 0 2 2"></svg></button>', "left:60px;top:200px"); add("word", '<button aria-label="Nazwa">Tekst</button>', "left:100px;top:200px;width:60px");
    add("edge", '<button title="Długa podpowiedź przy samym prawym brzegu okienka"></button>', "right:10px;top:200px"); add("none", '<div title="Rodzic"><button title="" aria-label="Celowo bez"></button></div>', "left:180px;top:200px").firstChild.style.cssText = "width:26px;height:26px";
    add("rows", '<button title="Limity\\nClaude: zostało 60%\\nTydzień: zostało 80%"></button>', "left:220px;top:200px"); add("plain", "<div></div>", "left:20px;top:240px");`);
  await page.move("#plain", 50); await page.move("#check", 200); let s = await page.run(`return { ...now(), title: check.title }`);
  ok(`${scheme}: Windows has nothing to show from the first moment, and ours waits`, s.title === "" && !s.open, s);
  await sleep(320); s = await page.run(`return now()`); const near = await page.run(`return box(check)`);
  ok(`${scheme}: our tooltip comes, whole inside the pop-up and off the button`, s.open && s.text === "Odśwież" && s.tip.x >= s.card.x && s.tip.right <= s.card.right && s.tip.y >= s.card.y && (s.tip.bottom <= near.y || s.tip.y >= near.bottom), { s, near });
  await sleep(150); await page.shot(`tip-page-${scheme}`);
  await page.move("#plain", 40); s = await page.run(`return { ...now(), title: check.title }`); ok(`${scheme}: gone with the pointer, and the title is back`, !s.open && s.title === "Odśwież", s);
  await page.move("#lone", 160); s = await page.run(`return now()`); ok(`${scheme}: the next one comes at once, and an icon says its name`, s.open && s.text === "Sama ikona", s);
  await page.move("#word"); s = await page.run(`return now()`); ok(`${scheme}: a button with words needs none`, !s.open, s);
  await page.move("#none button"); s = await page.run(`return now()`); ok(`${scheme}: an empty title means silence`, !s.open, s);
  await page.move("#edge"); s = await page.run(`return now()`); ok(`${scheme}: at the edge it moves aside`, s.open && s.tip.right <= s.card.right && s.tip.x >= s.card.x, s);
  await page.run(`edge.title = "Skopiowano"`); await sleep(30); s = await page.run(`return { ...now(), title: edge.title }`); ok(`${scheme}: a change is shown at once`, s.open && s.text === "Skopiowano" && s.title === "", s);
  s = await page.run(`const seen = []; new MutationObserver((all) => seen.push(...all)).observe(tip, { childList: true }); edge.title = "Skopiowano"; await new Promise((r) => setTimeout(r, 40)); return { ...now(), title: edge.title, drawn: seen.length }`); ok(`${scheme}: the same text written again draws nothing`, s.open && s.title === "" && s.drawn === 0, s);
  await page.move("#rows"); s = await page.run(`return { ...now(), kept: edge.title }`); ok(`${scheme}: more lines, and the changed title was kept`, s.text === "Limity\nClaude: zostało 60%\nTydzień: zostało 80%" && s.kept === "Skopiowano" && s.tip.height > 50, s); await sleep(120); await page.shot(`tip-rows-${scheme}`);
  await page.press(await page.move("#rows", 0)); await sleep(500); s = await page.run(`return now()`); ok(`${scheme}: a click hides it for as long as the pointer stays`, !s.open, s);
  await page.move("#plain", 40); await page.run(`lone.focus()`); await sleep(500); s = await page.run(`return now()`); ok(`${scheme}: focus given by the page shows nothing`, !s.open, s);
  await page.run(`dispatchEvent(new KeyboardEvent("keydown", { key: "Tab" })); document.querySelector("#rows").focus()`); await sleep(520); s = await page.run(`return now()`); ok(`${scheme}: focus from the keyboard does`, s.open && s.text.startsWith("Limity"), s);
  await page.run(`fire("close")`); s = await page.run(`return now()`); ok(`${scheme}: it leaves with the pop-up`, !s.open, s); await done(page);
}

/* ---- the bar asks for a window of its own ---- */
{ const page = await open("theme.css", "panel-0", 900, 48); await page.run(`document.body.innerHTML = '<button id="one" title="Szukaj" style="position:fixed;left:200px;top:6px;width:40px;height:36px"></button>'; await import("/tips.js");`);
  await page.move({ x: 20, y: 20 }, 50); await page.move("#one"); let s = await page.run(`return { ...now(), title: one.title, inside: document.querySelectorAll(".tipbox").length }`);
  ok("the bar draws nothing itself and says where the button is", s.asked.length === 1 && s.asked[0].text === "Szukaj" && s.asked[0].area.x === 200 && s.asked[0].area.width === 40 && s.inside === 0 && s.title === "", s);
  await page.move({ x: 500, y: 20 }, 60); s = await page.run(`return { ...now(), title: one.title }`); ok("and says when it is over", s.hidden === 1 && s.title === "Szukaj", s); await done(page); }

/* ---- that window ---- */
const view = (number, text, side, x = 170, y = 130) => ({ number, text, side, x, y, width: 340, height: 260 });
for (const scheme of ["dark", "light"]) {
  const page = await open("tip.html", "tip", 340, 260, { tip_state: view(1, "Szukaj", "top") }, scheme); const frames = () => page.run(`return calls.filter(([n]) => n === "tip_drawn").map(([, a]) => a)`);
  let [first] = await frames(); ok(`${scheme}: a page that has just loaded shows what is wanted, under the bar`, first?.number === 1 && first.frame.y === 8 && Math.abs(first.frame.x + first.frame.width / 2 - 170) < 1, first); await page.shot(`tip-window-${scheme}`);
  for (const [name, one, good] of [["over the shelf", view(2, "Kosz", "bottom"), ({ y, height }) => y + height === 252], ["at the left edge of the screen", view(3, "Dość długa nazwa programu", "bottom", 20), ({ x }) => x === 6], ["at the right edge", view(4, "Dość długa nazwa programu", "top", 330), ({ x, width }) => Math.abs(x + width - 334) < .01], ["beside a dock on the left", view(5, "Notatnik", "left", -30, 90), ({ x, y, height }) => x === 8 && Math.abs(y + height / 2 - 90) < 1], ["beside a dock on the right", view(6, "Notatnik", "right", 370, 90), ({ x, width }) => Math.abs(x + width - 332) < .01], ["a very long text", view(7, "Bardzo długi tytuł okna ".repeat(12), "bottom"), ({ x, y, width, height }) => width <= 300 && x >= 6 && y >= 0 && height < 252]]) {
    await page.run(`fire("tip", ${JSON.stringify(one)})`); const last = (await frames()).at(-1); ok(`${scheme}: ${name}`, last.number === one.number && good(last.frame), last); }
  await page.shot(`tip-long-${scheme}`); const before = (await frames()).length; await page.run(`fire("tip", ${JSON.stringify(view(3, "Stare", "top"))})`); ok(`${scheme}: an older request changes nothing`, (await frames()).length === before);
  await done(page);
}
console.log(logs.filter((one) => !/favicon/.test(one))); end();
