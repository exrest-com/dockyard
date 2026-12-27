// The assistant's mark: a sheet with all of them, choosing one in Dockyard Center, and every place where it stands.
import { look, end, style } from "./preview.mjs"; import { all, centre } from "./computer.mjs";
let bad = 0;
const ok = (name, good, seen = "") => { if (!good) bad++; console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(seen)); };
const NAMES = ["buddy", "smile", "voice", "spark", "comet", "bubble", "pointer", "robot", "ball"], logs = [];
const looks = (agent) => ({ style: style("dockyard"), docked: false, agent });
const resting = { messages: [], busy: false, shown: true, ask: null, options: { model: "sonnet", ask_first: true, trust_basic: true, allow_others: false, account: "" }, ready: true, problem: null, voice: null };
const MOVES = `const moves = () => document.getAnimations().filter((one) => one instanceof CSSAnimation && one.effect.target.closest?.(".orb") && one.playState === "running").length, rest = (ms = 60) => new Promise((r) => setTimeout(r, ms)), marks = () => [...document.querySelectorAll(".orb")].map((node) => node.dataset.mark ?? "").join();`;

for (const scheme of ["dark", "light"]) { // ---- the sheet ----
  const P = await look("island.html", { look: looks("buddy"), island_ready: [[], false], agent_state: resting }, "island", 900, 9 * 58 + 34, scheme);
  await P.run(`document.head.append(Object.assign(document.createElement("style"), { textContent: 'body { display: block; padding: 12px 18px; overflow: hidden; background: var(--solid); } .r { display: flex; align-items: center; gap: 20px; height: 58px; } .r > b { width: 58px; } .r > span { display: flex; align-items: center; gap: 14px; padding: 8px 12px; border-radius: 12px; background: var(--raised); } .r .orb { transition: none; }' }));
    const { sample } = await import("/agent-sign.js"), box = (className, sizes, name, level) => { const node = document.createElement("span"); node.className = className; node.style.setProperty("--level", level ?? 0); for (const size of sizes) { const mark = sample(name); mark.style.setProperty("--size", size + "px"); node.append(mark); } return node; };
    document.body.replaceChildren(...${JSON.stringify(NAMES)}.map((name) => { const row = document.createElement("div"); row.className = "r"; row.append(Object.assign(document.createElement("b"), { textContent: name }), box("", [16, 20, 24, 44], name), box("working", [16, 20, 24, 44], name), box("listening", [20], name, 0), box("listening", [20, 24], name, .5), box("listening", [20, 24], name, 1)); return row; }));
    await new Promise((r) => setTimeout(r, 100)); for (const one of document.getAnimations()) { one.pause(); one.currentTime = 900; }`);
  await P.shot(`agent-sign-${scheme}`, { x: 0, y: 0, width: 900, height: 9 * 58 + 34, scale: 2 }); logs.push(...P.log); await P.close();
}

{ // ---- the bar ----
  const answers = { look: looks("comet"), music_state: { track: null, player: false, starting: false }, github_news: { on: false, ready: true, unread: 0, arrived: [], latest: null }, panel_ready: { groups: [], shown: true, parts: { ...all }, status: { volume: 60, muted: false, network: "wifi", battery: null } } };
  const P = await look("panel.html", answers, "panel-0", 1400, 60);
  const set = (agent) => P.run(`${MOVES} fire("look", ${JSON.stringify(looks(agent))}); await rest(); const node = document.querySelector("#assistant > .orb"), box = node.getBoundingClientRect(); return { now: node.dataset.mark, w: Math.round(box.width), h: Math.round(box.height), many: node.children.length, moves: moves() }`);
  for (const name of NAMES) {
    const s = await set(name); ok(`the bar shows ${name}, and it stands still`, s.now === name && s.w === s.h && s.w >= 18 && s.many === 1 && s.moves === 0, s);
    const w = await P.run(`${MOVES} document.querySelector("#assistant").classList.add("working"); await rest(); const now = moves(); document.querySelector("#assistant").classList.remove("working"); await rest(); return [now, moves()]`); ok("  working moves it, and then it stops", w[0] > 0 && w[1] === 0, w);
    await P.shot(`agent-bar-${name}`, { x: 560, y: 0, width: 280, height: 60, scale: 3 });
  }
  { const s = await set("hexagon"); ok("one from a newer version is the usual one", s.now === "buddy", s); }
  { await set("voice"); const s = await set(undefined); ok("and so is no answer about it", s.now === "buddy", s); }
  await P.calm(); { const s = await P.run(`${MOVES} document.querySelector("#assistant").classList.add("working"); await rest(150); return moves()`); ok("with animations turned off it stands still", s === 0, s); }
  logs.push(...P.log); await P.close();
}

// ---- the conversation and the island ----
for (const [file, label] of [["assistant.html", "assistant"], ["island.html", "island"]]) {
  const P = await look(file, { look: looks("robot"), island_ready: [[], false], current_popup: label, agent_state: resting }, label, 420, 640);
  const s = await P.run(`${MOVES} const { createRun } = await import("/run.js"), run = createRun(); document.querySelector("#log")?.append(run.node); const first = marks(), still = moves(); fire("look", ${JSON.stringify(looks("smile"))}); await rest(); return { first, now: marks(), still }`);
  const same = (text, name) => text.length > 0 && text.split(",").every((one) => one === name);
  ok(`${label}: every mark follows the choice`, same(s.first, "robot") && same(s.now, "smile"), s);
  await P.run(`document.body.classList.add("shown", "working"); document.querySelector("#line")?.append("Otwieram Kalkulator"); await rest(400)`.replace("await rest", MOVES + " await rest")); await P.shot(`agent-in-${label}`);
  if (label === "assistant") {
    // The page must not show another mark before it knows which one was chosen.
    await P.send("Page.addScriptToEvaluateOnNewDocument", { source: `window.slow = { look: 250 }; window.marksSeen = new Set(); new MutationObserver(() => document.querySelectorAll("header > .orb").forEach((node) => marksSeen.add(node.dataset.mark ?? "empty"))).observe(document, { childList: true, subtree: true, attributes: true })` });
    await P.go(null, 700); const seen = await P.run(`return [...marksSeen]`); ok("nothing else flashes at the start", seen.join() === "empty,robot", seen);
  }
  logs.push(...P.log); await P.close();
}

{ // ---- choosing ----
  const P = await centre(); await P.run(`document.querySelectorAll(".section")[5].click(); for (let i = 0; i < 160 && !document.querySelector("#page .marks"); i++) await new Promise((r) => setTimeout(r, 50)); await new Promise((r) => setTimeout(r, 300))`);
  const state = () => P.run(`${MOVES} const picks = [...document.querySelectorAll(".mark-pick")], on = picks.filter((node) => node.ariaPressed === "true").map((node) => node.firstChild.dataset.mark), box = picks[0].parentNode.getBoundingClientRect(); return { all: picks.map((node) => node.firstChild.dataset.mark).join(), on: on.join(), said: picks.every((node) => node.textContent && !node.title), fits: picks.every((node) => node.scrollWidth <= node.clientWidth && node.getBoundingClientRect().right <= box.right), moves: moves(), preview: document.querySelector('.bit[data-part="assistant"] .orb, [data-piece="assistant"] .orb')?.dataset.mark }`);
  const first = await state(); ok("all are there with their names, and the usual one is chosen", first.all === NAMES.join() && first.on === "buddy" && first.said && first.fits && first.moves === 0 && first.preview === "buddy", first);
  const sent = await P.run(`document.querySelectorAll(".mark-pick")[4].click(); await new Promise((r) => setTimeout(r, 60)); return calls.filter(([name]) => name === "agent_sign").map(([, args]) => args.mark)`); ok("a click sends the choice", sent.join() === "comet", sent);
  await P.run(`fire("look", ${JSON.stringify(looks("comet"))}); await new Promise((r) => setTimeout(r, 80))`); const then = await state(); ok("the row and the preview follow, the samples stay", then.on === "comet" && then.preview === "comet" && then.all === NAMES.join(), then);
  const keys = await P.run(`document.querySelectorAll(".mark-pick")[1].focus(); return document.activeElement.textContent`); ok("they can be reached with the keyboard", keys.length > 0, keys);
  await P.shot("agent-choice"); logs.push(...P.log);
  const why = await P.run(`window.refuse = { agent_sign: "Nie udało się zapisać ustawień." }; document.querySelectorAll(".mark-pick")[2].click(); await new Promise((r) => setTimeout(r, 80)); return document.getElementById("note").textContent`); ok("a refusal says why", why.startsWith("Nie udało się"), why);
}
console.log(logs.filter((line) => !line.includes("favicon")));
if (bad) process.exitCode = 1;
end();
