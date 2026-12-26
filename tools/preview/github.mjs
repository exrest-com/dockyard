// The large GitHub window and the pop-up: window buttons, dragging by the header and moving icons. All data is made up.
import { look, sleep, end } from "./preview.mjs";
const who = { login: "someone", name: "Someone", avatar: "" }, firm = { login: "acme", name: "Acme", avatar: "" };
const when = new Date(Date.now() - 36e5).toISOString();
const repos = ["panel", "shop", "site"].map((name, i) => ({ name: "acme/" + name, owner: "acme", about: "A sample repository", url: "https://github.com/acme/" + name, private: true, archived: false, pushed: when, open: i, ci: ["good", "bad", null][i] }));
const changes = Array.from({ length: 14 }, (_, i) => ({ id: "x:" + i, kind: ["merged", "opened", "commit"][i % 3], repo: repos[i % 3].name, title: "Sample change number " + (i + 1), number: i % 3 === 2 ? null : 40 + i, count: 1 + (i % 4), into: null, who: "someone", when, url: "https://github.com/acme/panel" }));
const base = { github_state: { now: { me: who, owners: [who, firm], repos, changes }, trouble: null, unread: ["x:0"], added: [] }, github_repo: { branch: "main", ci: "good", pulls: [], changes: changes.slice(0, 3) }, popup_left: 0, looks: [] };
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
// Accounts, organisations and pins.
{
  const more = { name: "Other", login: "other", avatar: "" }, theirs = ["kit", "docs"].map((name) => ({ ...repos[0], name: "other/" + name, owner: "other", private: false, open: 0 }));
  const saved = (repo, name = repo.name) => ({ ...repo, saved: name });
  const own = { github_pinned: [["someone", []], ["acme", [saved(repos[0], "acme/old-panel")]]], github_signing: { on: false, code: null, trouble: null }, github_sign_in: { on: true, code: null, trouble: null }, github_accounts: [{ login: "someone", active: true, fine: true }, { login: "work", active: false, fine: true }, { login: "old", active: false, fine: false }], github_add_owner: { account: more, repos: theirs }, github_visit: { account: more, repos: theirs } };
  const p = await look("github.html", { ...base, ...own, github_place: null, github_maximized: false }, "github-window", 1280, 700);
  await p.send("Network.enable"); await p.send("Network.setBlockedURLs", { urls: ["*githubusercontent*"] }); // the names are made up, but someone may have them
  const click = (what) => p.run(`(${what}).click(); await new Promise((r) => setTimeout(r, 60))`);
  const tab = (name) => click(`document.querySelector('[data-tab="${name}"]')`);
  const names = () => p.run(`return [...document.querySelectorAll("#content .row b")].map((n) => n.textContent).join()`);
  const called = (name) => p.run(`return JSON.stringify(calls.filter(([n]) => n === "${name}").map(([, a]) => a))`);
  const is = (what, got, want) => ok(what, got === want, got === want ? "" : got);
  const pin = (at) => click(`document.querySelectorAll("#content .pin")[${at}]`);

  ok("pins are not asked about before they are needed", (await called("github_pinned")) === "[]");
  await tab("pinned");
  is("pinned repositories of everyone", await names(), "acme/panel");
  await tab("repos");
  is("a list shows what is pinned", await p.run(`return [...document.querySelectorAll("#content .pin")].map((n) => n.ariaPressed).join()`), "true,false,false");
  await p.shot("g-repos");
  await pin(1);
  is("pinning changes one entry", await called("github_pin"), JSON.stringify([{ owner: "acme", name: "acme/shop", saved: "acme/shop", on: true }]));
  is("the keyboard stays on the pin", await p.run(`const pins = [...document.querySelectorAll("#content .pin")]; pins[2].focus(); pins[2].click(); await new Promise((r) => setTimeout(r, 60)); const on = document.activeElement; on.click(); await new Promise((r) => setTimeout(r, 60)); return on.ariaLabel + "|" + document.activeElement.ariaLabel`), "Odepnij: acme/site|Przypnij: acme/site");
  is("the row stays closed", await p.run(`return String(document.body.classList.contains("inside"))`), "false");
  await tab("pinned"); await pin(0);
  is("unpinning", await names(), "acme/shop");
  is("a repository renamed on GitHub is found under its old name", await p.run(`return JSON.stringify(calls.filter(([n]) => n === "github_pin").at(-1)[1])`), JSON.stringify({ owner: "acme", name: "acme/panel", saved: "acme/old-panel", on: false }));
  await p.run(`window.refuse = { github_pin: { kind: "other", message: "No room" } }`); await pin(0);
  is("a refused change comes back", (await names()) + "|" + await p.run(`window.refuse = {}; return document.getElementById("trouble-text").textContent`), "acme/shop|No room");
  is("the trouble goes away with the next answer", await p.run(`fire("github", ${JSON.stringify(base.github_state)}); return String(document.getElementById("trouble").hidden)`), "true");
  await click(`document.querySelector('#owners [title="someone"]')`);
  ok("nothing pinned says how to pin", (await p.run(`return document.getElementById("note").textContent`)).includes("Pinezkę"));

  const add = async (text) => { await click(`document.querySelector("#owners .add")`); await p.run(`document.getElementById("added-name").value = ${JSON.stringify(text)}; document.getElementById("adding").requestSubmit(); await new Promise((r) => setTimeout(r, 60))`); };
  await tab("changes");
  await p.run(`window.refuse = { github_add_owner: { kind: "other", message: "Nobody" } }`); await add("nobody");
  is("someone who is not there", await p.run(`window.refuse = {}; return document.getElementById("adding-note").textContent`), "Nobody");
  await click(`document.querySelector("#owners .add")`);
  await p.run(`window.slow = { github_add_owner: 300 }; window.refuse = { github_add_owner: { kind: "other", message: "Late" } }`); await add("slow");
  await p.run(`dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }))`); await click(`document.querySelector("#owners .add")`);
  is("an answer to a name given up says nothing", await p.run(`await new Promise((r) => setTimeout(r, 400)); window.slow = {}; window.refuse = {}; return document.getElementById("adding").hidden + document.getElementById("adding-note").textContent`), "false");
  await click(`document.querySelector("#owners .add")`); await add("https://github.com/other");
  is("an added organisation opens with its repositories", await names(), "kit,docs");
  is("it has no list of changes", await p.run(`return String(!document.querySelector('[data-tab="changes"]').offsetWidth) + document.getElementById("title").textContent`), "trueOther");
  await p.shot("g-added");
  // Its list of pins has not come yet, so nobody knows which of them are pinned already.
  is("no pinning before its pins are known", await p.run(`const pins = [...document.querySelectorAll("#content .pin")]; pins[1].click(); return pins.map((n) => n.disabled).join() + calls.filter(([n, a]) => n === "github_pin" && a.owner === "other").length`), "true,true0");
  await p.run(`(await __TAURI__.core.invoke("github_pinned")).push(["other", ${JSON.stringify([saved(theirs[0])])}]); document.getElementById("refresh").click(); await new Promise((r) => setTimeout(r, 60)); fire("github", ${JSON.stringify({ ...base.github_state, added: [more] })})`);
  is("then those from its profile are marked", await p.run(`return [...document.querySelectorAll("#content .pin")].map((n) => n.ariaPressed + n.disabled).join()`), "truefalse,falsefalse");
  is("an organisation added in the other window brings its pins", await p.run(`const asked = () => calls.filter(([n]) => n === "github_pinned").length, was = asked(), third = { login: "third", name: "Third", avatar: "" };
    fire("github", ${JSON.stringify({ ...base.github_state, added: [more] })}); const same = asked() - was; fire("github", { ...${JSON.stringify(base.github_state)}, added: [${JSON.stringify(more)}, third] }); return same + "," + (asked() - was)`), "0,1");
  await p.run(`fire("github", { ...(${JSON.stringify(base.github_state)}), added: [${JSON.stringify(more)}] })`);
  is("it stays after a refresh", await names(), "kit,docs");
  await click(`document.querySelector("#owners .drop")`);
  is("removing goes back to everything", (await called("github_remove_owner")) + await p.run(`return document.getElementById("title").textContent + document.querySelectorAll("#owners .drop").length`), '[{"login":"other"}]Wszystko0');

  await click(`document.getElementById("account")`);
  is("accounts of this computer", await p.run(`return [...document.querySelectorAll("#accounts-list .name")].map((n) => n.firstChild.textContent).join()`), "someone,work,old,Dodaj konto");
  await sleep(200); await p.shot("g-accounts", { x: 0, y: 380, width: 640, height: 320, scale: 1.6 });
  await click(`document.querySelectorAll("#accounts-list button")[1]`);
  is("switching", (await called("github_switch")) + await p.run(`return document.getElementById("accounts").hidden`), '[{"login":"work"}]true');
  await p.run(`fire("github", { now: null, trouble: null, unread: [], added: [] })`);
  ok("nothing of the previous account is left", await p.run(`return document.querySelectorAll("#content .wait").length === 8 && document.getElementById("side").hidden`));
  await p.run(`answers = null; fire("github", { now: { me: { login: "work", name: "Work", avatar: "" }, owners: [{ login: "work", name: "Work", avatar: "" }], repos: [], changes: [] }, trouble: null, unread: [], added: [] })`.replace("answers = null; ", ""));
  is("the new account is shown", await p.run(`return document.querySelector("#account .name").textContent + document.getElementById("about").textContent`), "workKonto work · 0 repozytoriów");

  await click(`document.getElementById("account")`); await click(`document.querySelector("#accounts-list .add")`);
  ok("signing in waits for the code", await p.run(`return !document.getElementById("signing").hidden && document.getElementById("signing-go").disabled && !document.getElementById("content").offsetHeight`));
  await p.run(`fire("github-signing", { on: true, code: "AB12-CD34", trouble: null })`); await p.shot("g-code");
  await p.run(`(await __TAURI__.core.invoke("github_sign_in")).code = "AB12-CD34"`);
  is("older news does not take the place of newer", await p.run(`const at = (turn, code) => fire("github-signing", { on: Boolean(code), code, trouble: null, turn }); at(7, "AB12-CD34"); at(6, null); const one = !document.getElementById("signing").hidden; at(8, null); at(7, "AB12-CD34"); return one + "," + document.getElementById("signing").hidden`), "true,true");
  await click(`document.getElementById("account")`); await click(`document.querySelector("#accounts-list .add")`);
  is("asking again shows the code that is already there", await p.run(`return document.getElementById("code").textContent + document.getElementById("signing-go").disabled`), "AB12-CD34false");
  await p.run(`Object.defineProperty(navigator, "clipboard", { value: { writeText: async (t) => calls.push(["copied", t]) } })`);
  await click(`document.getElementById("signing-go")`);
  is("the code is copied and the page opens", (await called("copied")) + await called("github_open"), '["AB12-CD34"][{"url":"https://github.com/login/device"}]');
  await click(`document.getElementById("signing-stop")`);
  ok("it can be given up", (await called("github_sign_in_stop")) !== "[]" && await p.run(`return document.getElementById("signing").hidden && document.getElementById("empty").offsetHeight > 0`));
  await p.run(`fire("github-signing", { on: false, code: null, trouble: { kind: "other", message: "Too late" } })`);
  is("why it did not work", await p.run(`return document.getElementById("signing-text").textContent + document.getElementById("signing-go").textContent`), "Too lateSpróbuj jeszcze raz");
  await p.run(`fire("github-signing", { on: false, code: null, trouble: null })`);
  ok("the end hides it", await p.run(`return document.getElementById("signing").hidden`));

  const q = await look("github.html", { ...base, ...own, github_state: { now: null, trouble: { kind: "signedOut" }, unread: [], added: [] }, github_signing: { on: true, code: "ZX98-YW76", trouble: null }, current_popup: "github" }, "github", 1016, 720, "light");
  ok("a code from before the pop-up was closed", await q.run(`await new Promise((r) => setTimeout(r, 200)); return document.getElementById("code").textContent === "ZX98-YW76"`)); await q.shot("g-code-l");
  await q.run(`document.getElementById("signing-stop").click(); document.getElementById("fix").click()`);
  ok("signed out leads to the same code", await q.run(`return !document.getElementById("signing").hidden && calls.some(([n]) => n === "github_sign_in")`));
  const r = await look("github.html", { ...base, ...own, current_popup: "github" }, "github", 1016, 720);
  await r.run(`document.querySelector('[data-tab="repos"]').click(); await new Promise((r) => setTimeout(r, 300))`); await r.shot("g-popup-repos");
  a.log.push(...p.log, ...q.log, ...r.log);
}
console.log([...a.log, ...b.log, ...c.log].filter((l) => !l.includes("favicon"))); end();
