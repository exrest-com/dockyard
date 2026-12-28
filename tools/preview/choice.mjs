// Our own drop-down list (ui/choice.js): mouse, keyboard, edges, what closes it, and how it looks. First alone, on a small card, then on the GitHub page.
import { look, end, style, sleep } from "./preview.mjs";
let bad = 0;
const ok = (what, right, seen) => { if (!right) bad++; console.log(right ? "ok  " : "BAD ", what, JSON.stringify(seen)); };
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const PORT = process.env.PREVIEW_PORT ?? 9555, pages = [];
const NOTE = '<svg viewBox="0 0 20 20"><path d="M8 14.5V5l7-1.5v9"/><circle cx="6" cy="14.5" r="2"/><circle cx="13" cy="12.5" r="2"/></svg>', PICTURE = "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><circle cx="8" cy="8" r="8" fill="#5fb3a3"/></svg>');
const places = [{ value: "aeri", name: "Aeri", icon: NOTE, about: "Lekki odtwarzacz" }, { value: "edge", name: "Microsoft Edge", icon: PICTURE }, { value: "chrome", name: "Chrome" }, { value: "own", name: "Osobne okno", about: "Bez kart i paska adresu" }];
const many = Array.from({ length: 30 }, (_, i) => ({ value: `v${i}`, name: `Głos ${i + 1}` }));

/** A card like Dockyard Center: rows that are labels, and a page that scrolls and cuts what sticks out. */
async function open(scheme = "dark", mac = false, w = 420, h = 420) {
  const page = await look("theme.css", mac ? { look: { style: style("macos"), docked: true } } : {}, "center-window", w, h, scheme);
  await page.run(`document.head.innerHTML = ["theme", "popup", "center", "choice"].map((name) => '<link rel="stylesheet" href="/' + name + '.css">').join(""); document.body.className = "glass"; document.body.style.opacity = 1;
    document.body.innerHTML = '<main><section id="page"><div class="panel" style="overflow:hidden"></div><div style="height:900px"></div></section></main>';
    await Promise.all([...document.querySelectorAll("link")].map((one) => new Promise((r) => (one.onload = r))));
    const { choice } = await import("/choice.js"); window.picked = []; window.changed = []; window.escaped = 0; addEventListener("keydown", ({ key }) => key === "Escape" && escaped++);
    const row = (name) => { const label = document.createElement("label"), node = choice({ label: name, onpick: (value) => picked.push(value) }); label.className = "card"; label.innerHTML = "<span><b>" + name + "</b><small>Opis wiersza</small></span>"; label.append(node); document.querySelector(".panel").append(label); node.addEventListener("change", ({ target }) => changed.push(target.value)); return node; };
    window.one = row("Odtwarzacz"); window.two = row("Głos"); window.three = row("Pusta"); one.fill(${JSON.stringify(places)}); two.fill(${JSON.stringify(many)}); one.value = "edge"; two.value = "v20"; await new Promise((r) => setTimeout(r, 150));
    window.list = () => document.querySelector(".choice-list"); window.box = (n) => { const b = n.getBoundingClientRect(); return { l: Math.round(b.left), t: Math.round(b.top), r: Math.round(b.right), b: Math.round(b.bottom) }; };`);
  pages.push(page); return page;
}
const press = async (page, key, code = key, extra = {}) => { const text = key.length === 1 ? { text: key } : key === "Enter" ? { text: "\r" } : {}; const wvk = { Enter: 13, Escape: 27, Tab: 9, " ": 32, ArrowUp: 38, ArrowDown: 40, Home: 36, End: 35, PageDown: 34, PageUp: 33 }[key]; for (const type of ["keyDown", "keyUp"]) await page.send("Input.dispatchKeyEvent", { type, key, code, windowsVirtualKeyCode: wvk, ...(type === "keyDown" && text), ...extra }); };
const mouse = async (page, target, click = true) => { const [x, y] = await page.run(`const b = (${target}).getBoundingClientRect(); return [b.left + b.width / 2, b.top + b.height / 2]`); await page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y }); if (click) for (const type of ["mousePressed", "mouseReleased"]) await page.send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 }); };
const read = (page) => page.run(`const l = list(), a = document.activeElement; return { open: Boolean(l), told: [one, two].map((n) => n.ariaExpanded).join(), rows: l ? l.children.length : 0, chosen: l ? [...l.children].filter((n) => n.ariaSelected === "true").map((n) => n.querySelector(".choice-name").textContent).join() : null, active: l?.querySelector(".choice-active .choice-name")?.textContent ?? null, named: l ? document.getElementById(a.getAttribute("aria-activedescendant"))?.querySelector(".choice-name").textContent ?? null : a.getAttribute("aria-activedescendant"), one: [one.value, one.innerText.trim()].join(), two: two.value, picked: picked.join(), changed: changed.join(), escaped, focus: a === one ? "one" : a === two ? "two" : a.tagName }`);

/* ---- mouse ---- */
{
  const P = await open(); let seen = await read(P);
  ok("closed, it is a button with the present name", !seen.open && seen.one === "edge,Microsoft Edge" && seen.told === "false,false", seen);
  ok("it is a combo box with a name for screen readers", same(await P.run(`return [one.role, one.ariaHasPopup, one.ariaLabel, one.type]`), ["combobox", "listbox", "Odtwarzacz", "button"]));
  await sleep(150); await P.shot("choice-closed");
  await mouse(P, "one"); seen = await read(P); ok("a click opens the list at the chosen one", seen.open && seen.rows === 4 && seen.chosen === "Microsoft Edge" && seen.active === "Microsoft Edge" && seen.named === "Microsoft Edge" && seen.told === "true,false" && seen.focus === "one", seen);
  await sleep(250); await P.shot("choice-open"); const where = await P.run(`return { list: box(list()), button: box(one), clip: box(document.querySelector(".panel")), top: document.elementFromPoint(box(list()).l + 30, box(list()).b - 12).closest(".choice-list") !== null }`);
  ok("it stands under the button, over the edge of the panel that cuts", where.list.t === where.button.b + 6 && where.list.b > where.clip.b && where.top && where.list.r <= 412 - 8, where);
  await mouse(P, `list().children[3]`, false); ok("the pointer marks a row", (await read(P)).active === "Osobne okno"); await mouse(P, `list().children[3]`); seen = await read(P);
  ok("a click chooses, tells once and closes", !seen.open && seen.one === "own,Osobne okno" && seen.picked === "own" && seen.changed === "own" && seen.focus === "one" && seen.told === "false,false", seen);
  await mouse(P, "one"); await mouse(P, `list().children[3]`); seen = await read(P); ok("the same one again changes nothing", !seen.open && seen.picked === "own", seen);
  await mouse(P, "one"); await mouse(P, "one"); ok("a second click on the button closes it", !(await read(P)).open);
  await mouse(P, "one"); await P.run(`two.click()`); seen = await read(P); ok("another list takes its place", seen.open && seen.told === "false,true" && seen.rows === 30, seen);
  await mouse(P, `document.querySelector("#page")`); ok("a click beside closes it", !(await read(P)).open);
  await mouse(P, "one.parentElement.querySelector('b')"); seen = await read(P); ok("a click on the name of its row opens it once", seen.open && seen.told === "true,false", seen); await P.run(`list().querySelector(".choice-words").click(); return 0`); ok("a click in the list does not open it again", !(await read(P)).open);
  for (const [name, how] of [["scrolling the page", `document.querySelector("#page").scrollTop = 40`], ["a window that loses focus", `window.dispatchEvent(new Event("blur"))`], ["a pop-up that closes", `dispatchEvent(new Event("popup-close"))`], ["a row that goes away", `one.parentElement.hidden = true`]]) {
    await P.run(`document.querySelector("#page").scrollTop = 0; one.parentElement.hidden = false; await new Promise((r) => setTimeout(r, 60)); one.click()`); const was = (await read(P)).open; await P.run(how); await sleep(80); ok(`${name} closes it`, was && !(await read(P)).open, was);
  }
  await P.run(`one.parentElement.hidden = false; two.click(); list().scrollTop = 20; await new Promise((r) => setTimeout(r, 60))`); ok("scrolling the list itself does not", (await read(P)).open); await P.run(`two.click()`);
  await P.run(`three.click()`); ok("an empty list does not open", !(await read(P)).open); await P.run(`one.disabled = true; one.click()`); await mouse(P, "one"); ok("neither does a disabled one", !(await read(P)).open); await P.shot("choice-disabled"); await P.run(`one.disabled = false`);
}

/* ---- keyboard ---- */
{
  const P = await open(); await P.run(`one.focus()`);
  for (const key of ["Enter", " ", "ArrowDown", "ArrowUp"]) { await press(P, key); const seen = await read(P); await press(P, "Escape"); const after = await read(P); ok(`“${key}” opens it, Escape closes only the list`, seen.open && seen.active === "Microsoft Edge" && !after.open && after.escaped === 0 && after.focus === "one" && after.picked === "", [seen.active, after]); }
  await press(P, "Escape"); ok("with the list closed Escape goes to the page", (await read(P)).escaped === 1);
  await press(P, "Enter"); const steps = []; for (const key of ["ArrowDown", "ArrowDown", "ArrowDown", "Home", "ArrowUp", "End", "PageUp"]) { await press(P, key); const seen = await read(P); steps.push(seen.active); if (seen.named !== seen.active) steps.push("not told"); }
  ok("arrows, Home and End move and stop at the ends", same(steps, ["Chrome", "Osobne okno", "Osobne okno", "Aeri", "Aeri", "Osobne okno", "Aeri"]), steps);
  await press(P, " "); let seen = await read(P); ok("Space chooses", !seen.open && seen.one === "aeri,Aeri" && seen.picked === "aeri", seen);
  await press(P, "o", "KeyO"); seen = await read(P); ok("a letter opens it at that name", seen.open && seen.active === "Osobne okno" && seen.one === "aeri,Aeri", seen); await press(P, "Enter"); seen = await read(P); ok("Enter chooses", !seen.open && seen.picked === "aeri,own" && seen.changed === "aeri,own", seen);
  await press(P, "Enter"); await press(P, "m", "KeyM"); await press(P, "i", "KeyI"); ok("a few letters are one word", (await read(P)).active === "Microsoft Edge"); await press(P, "Tab"); seen = await read(P); ok("Tab chooses and goes on", !seen.open && seen.one === "edge,Microsoft Edge" && seen.focus === "two", seen);
  await sleep(750); await press(P, "Enter"); seen = await read(P); ok("a long list opens at the chosen one, in sight", seen.active === "Głos 21" && await P.run(`const l = box(list()), a = box(list().querySelector(".choice-active")); return a.t >= l.t && a.b <= l.b && list().scrollHeight > list().clientHeight`), seen);
  await press(P, "g", "KeyG"); await press(P, "g", "KeyG"); ok("the same letter walks through the names", (await read(P)).active === "Głos 23", (await read(P)).active); await sleep(250); await P.shot("choice-long"); await press(P, "PageDown"); ok("a page further is the end", (await read(P)).active === "Głos 30", (await read(P)).active); await press(P, "Escape");
  await press(P, "a", "KeyA", { modifiers: 2 }); ok("a shortcut is not a letter", !(await read(P)).open);
}

/* ---- like a select ---- */
{
  const P = await open(); await P.run(`window.kept = one.querySelector(".choice-name"); one.fill(${JSON.stringify(places)})`); ok("the same list changes nothing", await P.run(`return kept.isConnected`));
  const said = await P.run(`const seen = []; one.value = "nie ma"; seen.push(one.value, one.innerText.trim()); one.value = "chrome"; seen.push(one.value); one.fill([{ value: "x", name: "Iks" }, { value: "chrome", name: "Chrome 2" }]); seen.push(one.value, one.innerText.trim()); one.fill([{ value: "x", name: "Iks" }]); seen.push(one.value); one.fill([]); seen.push(one.value, three.value); one.fill(${JSON.stringify(places)}); seen.push(one.options.map((o) => o.text).join("|"), picked.length, changed.length); return seen`);
  ok("values, a new list and no events of its own", same(said, ["", "", "chrome", "chrome", "Chrome 2", "x", "", "", "Aeri|Microsoft Edge|Chrome|Osobne okno", 0, 0]), said);
  await P.run(`one.click(); one.fill([{ value: "a", name: "Nowa" }, { value: "b", name: "Druga" }])`); const seen = await read(P); ok("a list that changes while it is open stays open", seen.open && seen.rows === 2 && seen.chosen === "Nowa" && seen.active === "Nowa", seen); await P.run(`one.click()`); ok("nothing is left behind", await P.run(`return document.querySelectorAll(".choice-list").length === 0 && !one.hasAttribute("aria-controls")`));
}

/* ---- edges ---- */
for (const [name, w, h, css, check] of [
  ["low", 420, 420, "position:fixed;right:24px;bottom:20px", (s) => s.list.b === s.button.t - 6 && s.up],
  ["left", 420, 420, "position:fixed;left:16px;top:60px;max-width:70px", (s) => s.list.l === s.button.l && !s.up],
  ["right", 420, 420, "position:fixed;right:18px;top:60px;max-width:70px", (s) => s.list.r === s.button.r && !s.up],
  ["tiny", 230, 190, "position:fixed;left:20px;top:80px", () => true],
]) {
  const P = await open("dark", false, w, h); await P.run(`document.body.append(two); two.style.cssText = "${css}"; ${name === "left" || name === "right" ? `two.fill(${JSON.stringify(places)});` : ""} two.click(); await new Promise((r) => setTimeout(r, 250))`);
  const seen = await P.run(`return { list: box(list()), button: box(two), card: box(document.body), up: list().classList.contains("up"), rows: list().clientHeight }`), { list, card } = seen;
  ok(`near an edge: ${name}`, check(seen) && list.l >= card.l + 8 && list.r <= card.r - 8 && list.t >= card.t + 8 && list.b <= card.b - 8 && seen.rows >= 70, seen); await P.shot(`choice-edge-${name}`);
}

/* ---- looks ---- */
for (const [name, scheme, mac] of [["light", "light", false], ["mac-dark", "dark", true], ["mac-light", "light", true]]) {
  const P = await open(scheme, mac); await P.run(`one.focus(); one.click(); await new Promise((r) => setTimeout(r, 250))`); await mouse(P, `list().children[2]`, false); await P.shot(`choice-${name}`);
  const seen = await P.run(`const s = getComputedStyle(list()); return [s.backgroundImage.includes("url("), parseFloat(s.borderRadius) >= 14, getComputedStyle(list().querySelector('[aria-selected="true"] .choice-tick')).visibility, [...list().querySelectorAll('[aria-selected="false"] .choice-tick')].every((n) => getComputedStyle(n).visibility === "hidden")]`); ok(`glass, round corners and one tick: ${name}`, same(seen, [true, true, "visible", true]), seen);
}
{ const P = await open(); await P.calm(); await P.run(`one.click(); await new Promise((r) => setTimeout(r, 60))`); ok("without animations it is there at once", await P.run(`return getComputedStyle(list()).opacity === "1"`)); }

/* ---- GitHub: the branch ---- */
{
  const entries = [{ name: "src", path: "src", folder: true, size: null }, { name: "main.rs", path: "main.rs", folder: false, size: 120 }], branches = ["main", "nowy-wyglad", "poprawki"], commit = "0123456789abcdef0123456789abcdef01234567";
  const data = (branch, path = "") => ({ branch, branches, path, entries, folder: true });
  const page = await look("github.html", { current_popup: "github-window", popup_corner: [0, 0], github_place: { owner: "", tab: "repos", trail: [{ look: { what: "files", repo: "acme/panel", path: "src" } }], marks: [], wanted: "", at: 0 }, github_state: { now: { me: "ania", owners: [], repos: [{ name: "acme/panel" }], changes: [] }, trouble: null, unread: [], added: [], order: [], folded: [], pins: null }, looks: [{ look: { what: "files", repo: "acme/panel", path: "src" }, data: data(commit, "src") }] }, "github-window", 900, 600, "light");
  pages.push(page); await sleep(400); const seen = await page.run(`const b = document.querySelector("#branch"); b.click(); await new Promise((r) => setTimeout(r, 300)); return [document.querySelectorAll("select").length, b.offsetWidth > 0, b.innerText.trim(), b.options.map((o) => o.text).join(), b.title]`);
  ok("GitHub has our list with the branches", same(seen, [0, true, "commit 0123456", "commit 0123456,main,nowy-wyglad,poprawki", "Gałąź"]), seen); await page.shot("choice-github");
  const asked = await page.run(`document.querySelectorAll(".choice-list [role=option]")[3].click(); await new Promise((r) => setTimeout(r, 200)); return calls.filter(([n]) => n === "github_look").at(-1)[1].look`); ok("another branch opens the folder from the top", asked.branch === "poprawki" && asked.path === "" && asked.repo === "acme/panel", asked);
}

console.log(pages.flatMap(({ log }) => log).filter((line) => !line.includes("favicon")));
if (bad) process.exitCode = 1;
end();
