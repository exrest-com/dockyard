// OpenBot on a server in Dockyard Center (ui/center-openbot.js), on the real page: pasting the address and the key, a refusal, a slow answer,
// disconnecting, and what is said about the key. Nothing is asked for real: the program is made up.
import { end, look } from "./preview.mjs"; import { all, answers } from "./computer.mjs";
const ok = (name, good, extra = "") => { console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(extra)); if (!good) process.exitCode = 1; };
const KEY = "k".repeat(43), URL_ = "https://signal.example.org/v1/mcp/mcp-abc", logs = [];

/** What src/openbot.rs does. `late` holds an answer back, `refuse` turns a command down, `allowed` says whether the key covers chats. */
function pretend() {
  const plain = __TAURI__.core.invoke, rig = (window.rig = { host: null, late: 0, refuse: null, allowed: null });
  const news = () => (rig.tardy ? queueMicrotask(() => queueMicrotask(() => queueMicrotask(() => fire("openbot-server")))) : fire("openbot-server")); // the news may come before the answer or after it
  const does = {
    openbot_server: () => rig.host, openbot_chats: () => ({ allowed: rig.host && rig.allowed, lasts: {} }),
    openbot_connect: ({ address }) => { rig.host = new URL(address).host; news(); },
    openbot_disconnect: () => { rig.host = null; news(); },
  };
  __TAURI__.core.invoke = async (name, args) => {
    if (!does[name]) return plain(name, args);
    calls.push([name, args]);
    const asks = ["openbot_server", "openbot_chats"].includes(name);
    if (!asks && rig.late) await new Promise((r) => setTimeout(r, rig.late));
    if (!asks && rig.refuse) throw rig.refuse;
    return does[name](args ?? {});
  };
}
const TOOLS = `const $ = (what) => document.querySelector(what), rest = (ms = 80) => new Promise((r) => setTimeout(r, ms)), sent = (name) => calls.filter(([one]) => one === name).map(([, args]) => args);
  const seen = (n) => Boolean(n?.checkVisibility()), [address, key] = document.querySelectorAll(".server-form input"), [join] = document.querySelectorAll(".server-form button"), leave = $(".server .card .quiet");
  const now = () => ({ about: $(".server small").textContent, form: seen($(".server-form")), how: seen(document.querySelectorAll(".server > .tip")[1]), less: seen(document.querySelectorAll(".server > .tip")[0]), risk: seen($(".server > .terms")), leave: seen(leave), local: seen($(".server").closest(".tab-page").querySelector(":scope > .tip")), values: [address.value, key.value], note: $("#note").textContent, focus: document.activeElement?.placeholder || document.activeElement?.textContent });
  const cut = () => [...document.querySelectorAll(".server :is(b, small, button, p, input)")].filter((n) => seen(n) && n.tagName !== "INPUT" && n.scrollWidth > n.clientWidth + 1).map((n) => n.textContent);
  const out = () => { const home = $(".server").getBoundingClientRect(); return [...document.querySelectorAll(".server *")].filter((n) => seen(n) && !n.closest("svg")).filter((n) => { const b = n.getBoundingClientRect(); return b.left < home.left - 1 || b.right > home.right + 1; }).map((n) => n.className || n.tagName); };`;
async function open({ width = 748, height = 700, scheme = "dark", host = null } = {}) {
  const page = await look("theme.css", { ...answers(all) }, "center-window", width, height, scheme);
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `(${pretend})(); rig.host = ${JSON.stringify(host)};` });
  await page.send("Emulation.setFocusEmulationEnabled", { enabled: true });
  await page.go(`http://127.0.0.1:${process.env.PREVIEW_PORT ?? 9555}/center.html`, 400);
  await page.run(`const rest = (ms) => new Promise((r) => setTimeout(r, ms)); document.querySelectorAll(".section")[2].click(); await rest(350); [...document.querySelectorAll('[role="tab"]')].find((n) => n.textContent.trim() === "OpenBot" && n.checkVisibility()).click(); await rest(250); document.querySelector(".server").scrollIntoView({ block: "end" });`);
  return { ...page, run: (code) => page.run(TOOLS + code) };
}
const done = async (page) => { logs.push(...page.log.filter((line) => !line.includes("favicon"))); await page.close(); };

{ const page = await open(); let s = await page.run(`return { ...now(), cut: cut(), out: out(), kind: key.type }`);
  ok("without a server there is a form and what to know", s.form && s.how && s.risk && !s.leave && s.local && s.kind === "password" && !s.cut.length && !s.out.length, s); await page.shot("center-openbot-form");
  s = await page.run(`join.click(); await rest(); return { ...now(), sent: sent("openbot_connect") }`); ok("an empty form only shows where to write", !s.sent.length && s.focus === "Adres (URL)", s);
  s = await page.run(`rig.refuse = "Serwer nie przyjął klucza"; address.value = "${URL_}"; key.value = "${KEY}"; join.click(); await rest(); return now()`);
  ok("a refusal is said and what was pasted stays", s.form && s.note.includes("nie przyjął") && s.values.join() === `${URL_},${KEY}`, s);
  s = await page.run(`rig.refuse = null; rig.late = 300; join.click(); await rest(60); const during = { ...now(), off: join.ariaDisabled, held: key.readOnly }; join.click(); await rest(500); return { during, ...now(), sent: sent("openbot_connect") }`);
  ok("a slow answer is waited for and asked once", s.during.about.startsWith("Sprawdzam") && s.during.off === "true" && s.during.held && s.during.note === "" && s.sent.length === 2 && s.sent[1].address === URL_ && s.sent[1].key === KEY, s);
  ok("then the key is nowhere on the page", s.about === "Połączono: signal.example.org" && !s.form && s.leave && !s.local && !s.how && !s.less && s.values.join("") === "" && s.focus === "Rozłącz", s); await page.shot("center-openbot-joined");
  s = await page.run(`rig.late = 0; leave.click(); await rest(40); leave.click(); const doubt = { about: now().about, text: leave.textContent, sent: sent("openbot_disconnect").length }; leave.dispatchEvent(new PointerEvent("pointerleave", { pointerType: "touch" })); await rest(750); leave.click(); await rest(); return { ...now(), doubt, sent: sent("openbot_disconnect").length }`); ok("disconnecting asks first, and a double click is not an answer", s.doubt.sent === 0 && s.doubt.text === "Na pewno?" && s.doubt.about.includes("Rozmowy z agentami znikną"), s.doubt); ok("disconnecting brings the form back", s.sent === 1 && s.form && !s.leave && s.local && s.focus === "Adres (URL)", s);
  s = await page.run(`rig.host = "other.example.org"; fire("openbot-server"); await rest(); return now()`); ok("a change made in the other Center is seen", s.about.endsWith("other.example.org") && !s.form, s); await done(page); }
{ const page = await open(); let s = await page.run(`rig.tardy = true; address.value = "${URL_}"; key.value = "${KEY}"; join.click(); await rest(); return now()`); ok("news that comes late does not take the keyboard away", s.focus === "Rozłącz" && s.leave, s);
  s = await page.run(`rig.late = 200; leave.click(); await rest(750); leave.click(); await rest(40); const about = now().about; await rest(300); return { ...now(), during: about }`); ok("also while disconnecting", s.focus === "Adres (URL)" && s.during === "Rozłączam…" && s.form, s); await done(page); }
{ const page = await open({ width: 900, scheme: "light", host: "a-very-long-name-of-a-server.somewhere.example.org" }), s = await page.run(`return { ...now(), cut: cut(), out: out() }`); ok("a long name of a server fits", s.leave && !s.cut.length && !s.out.length, s); await page.shot("center-openbot-light"); await done(page); }
for (const [name, scheme] of [["dark", "dark"], ["light", "light"]]) {
  const page = await open({ scheme, host: "signal.example.org" }); let s = await page.run(`const before = now().less; fire("openbot-chats", { allowed: false, lasts: {} }); await rest(); return { before, ...now(), cut: cut(), out: out(), text: document.querySelector(".server > .tip").textContent }`);
  ok(`a connection without chats says how to make one with them, ${name}`, !s.before && s.less && !s.how && !s.risk && s.leave && s.text.includes("„Chats”") && s.text.includes("nowe połączenie") && !s.cut.length && !s.out.length, s); await page.shot(`center-openbot-less-${name}`);
  s = await page.run(`rig.host = "new.example.org"; rig.allowed = true; fire("openbot-server"); await rest(); return now()`); ok(`and a new one ends it, ${name}`, !s.less && s.about.endsWith("new.example.org"), s); await done(page);
}
console.log(logs); end();
