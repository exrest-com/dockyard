// Talking to the agents of an OpenBot server: the conversation in the pop-up (ui/openbot-talk.js), the notes by the bar (ui/openbot-notice.js)
// and the pictures of agents in Dockyard Center (ui/center-faces.js, ui/cutout.js). The program and the server are made up.
import { end, look, sleep, style } from "./preview.mjs"; import { agentOf, all, answers, botOf } from "./computer.mjs";
const ok = (name, good, seen = "") => { console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(seen)); if (!good) process.exitCode = 1; };
const PORT = process.env.PREVIEW_PORT ?? 9555, NOW = Math.floor(Date.now() / 1000), logs = [];
const crew = botOf({ installed: false, version: null, running: false, server: true, agents: ["Ada", "Bruno", "Celina"].map((name, i) => ({ ...agentOf(name), id: `id-${name}`, status: ["ready", "working", "ready"][i] })) });
const top = { look: { style: style("macos"), docked: true, explorer: "columns" } };
const done = async (page) => { logs.push(...page.log.filter((line) => !line.includes("favicon"))); await page.close(); };

/** What src/openbot/talks.rs does, without a server. `refuse` turns an order down before it is kept. */
function pretend(start) {
  const plain = __TAURI__.core.invoke, rig = (window.rig = { talks: start.talks ?? {}, about: start.about ?? null, unread: start.unread ?? [], refuse: null, next: 1, whole: start.whole ?? {} });
  const news = (agent) => fire("openbot-talk", agent), mine = (agent) => (rig.talks[agent] ??= { task: null, said: [], unread: false });
  rig.set = (agent, request, more) => { Object.assign(mine(agent).said.find((one) => one.request === request), more); news(agent); };
  const does = {
    openbot_about: () => rig.about, openbot_unread: () => rig.unread, openbot_talk: ({ agent }) => { rig.unread = rig.unread.filter((id) => id !== agent); return structuredClone({ ...mine(agent), allowed: start.allowed ?? (rig.whole[agent] ? true : null), chat: rig.whole[agent] ?? null }); },
    openbot_older: async ({ agent }) => { await new Promise((r) => setTimeout(r, 60)); const one = rig.whole[agent]; one.more = false; one.lines.unshift(...Array.from({ length: 6 }, (_, i) => ({ id: `d${i}`, by: i % 2 ? "agent" : "person", text: `Dawne ${i % 2 ? "słowa" : "pytanie"} ${i}`, at: one.lines[0].at - 9000 + i }))); news(agent); },
    openbot_say: ({ agent, text }) => { if (rig.refuse) throw rig.refuse; mine(agent).said.push({ request: `q${rig.next++}`, text, at: Date.now() / 1000, state: "sending" }); news(agent); },
    openbot_say_again: ({ agent, request }) => rig.set(agent, request, { state: "going", why: null }), openbot_talk_end: ({ agent }) => { const talk = mine(agent); Object.assign(talk, { task: null, said: talk.said.filter(({ state }) => ['sending', 'going', 'needsPerson'].includes(state)) }); news(agent); },
  };
  __TAURI__.core.invoke = async (name, args) => { if (!does[name]) return plain(name, args); calls.push([name, args]); return does[name](args ?? {}); };
}
const TOOLS = `const $ = (what) => document.querySelector(what), rest = (ms = 60) => new Promise((r) => setTimeout(r, ms)), sent = (name) => calls.filter(([one]) => one === name).map(([, args]) => args), text = $("#text");
  const press = (key, more = {}) => document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...more }));
  const now = () => ({ talk: Boolean($("#talk")?.checkVisibility()), list: Boolean($("#list")?.checkVisibility()), who: $("#whom")?.textContent, does: $("#does")?.textContent, log: [...($("#log")?.children ?? [])].map((n) => [n.className, n.innerText.trim()].join(": ")), focus: document.activeElement?.id, off: $("#send")?.disabled, fresh: Boolean($("#fresh")?.checkVisibility()), wrong: $("#wrong")?.textContent });`;
async function open(start = {}, extra = {}, scheme = "dark") {
  const page = await look("theme.css", { current_popup: "openbot", popup_corner: [300, 0], openbot_state: crew, openbot_faces: {}, install_state: [], ...extra }, "openbot", 356, 580, scheme);
  await page.send("Page.addScriptToEvaluateOnNewDocument", { source: `(${pretend})(${JSON.stringify(start)});` });
  await page.send("Emulation.setFocusEmulationEnabled", { enabled: true });
  await page.go(`http://127.0.0.1:${PORT}/openbot.html`, 500);
  return { ...page, run: (code) => page.run(TOOLS + code) };
}

/* ---- the conversation ---- */
{ const page = await open(); let s = await page.run(`return now()`);
  ok("the list comes first", s.list && !s.talk, s);
  s = await page.run(`$(".agent[data-id=id-Ada]").click(); await rest(); return { ...now(), high: document.body.offsetHeight }`);
  ok("a click on an agent opens the conversation", s.talk && !s.list && s.who === "Ada" && s.does === "wolny" && s.focus === "text" && s.off && !s.fresh && s.log.length === 1 && s.log[0].startsWith("empty") && s.high === 560, s); await page.shot("talk-empty");
  s = await page.run(`text.value = "Przygotuj raport\\nz tygodnia"; text.dispatchEvent(new Event("input")); press("Enter", { shiftKey: true }); const before = sent("openbot_say").length; press("Enter"); await rest(); return { ...now(), before, sent: sent("openbot_say"), left: text.value }`);
  ok("Enter sends, Shift+Enter does not", s.before === 0 && s.sent.length === 1 && s.sent[0].agent === "id-Ada" && s.sent[0].text === "Przygotuj raport\nz tygodnia" && s.left === "" && s.log[1] === "state going: Wysyłam…" && !s.fresh, s);
  s = await page.run(`rig.set("id-Ada", "q1", { state: "going" }); await rest(); const going = now(); rig.set("id-Ada", "q1", { state: "needsPerson" }); await rest(); const needs = now(); rig.set("id-Ada", "q1", { state: "done", ended: 5, answer: "## Raport\\n\\n**Trzy** sprawy:\\n- jedna\\n- druga <img src=x onerror=alert(1)>\\n\\n\`\`\`\\nkod\\n\`\`\`" }); await rest(); return { going: going.log[1], needs: needs.log[1], ...now(), parts: ["b", "li", "pre", "img"].map((tag) => $(".answer").querySelectorAll(tag).length).join() }`);
  ok("the answer comes in, and a stranger's HTML stays text", s.going.includes("pracuje nad tym") && s.needs.includes("tylko w OpenBocie") && s.log[1].startsWith("answer: Raport") && s.log[1].includes("<img") && s.parts === "1,2,1,0" && s.fresh, s); await page.shot("talk-answer");
  s = await page.run(`text.value = "Jeszcze"; text.dispatchEvent(new Event("input")); $("#back").click(); await rest(); const list = now(); $(".agent[data-id=id-Bruno]").click(); await rest(); const other = { ...now(), text: text.value }; const turned = sent("openbot_turn").map(({ agent }) => agent).join(); press("Escape"); await rest(); const back = now(); $(".agent[data-id=id-Ada]").click(); await rest(); return { list: list.list && !list.talk, other, back: back.list && document.querySelector("#talk").hidden === false, kept: text.value, turned, closed: sent("close_popup").length }`);
  ok("every agent has its own conversation and draft, Escape goes back to the list", s.list && s.other.who === "Bruno" && s.other.text === "" && s.other.log.length === 1 && s.other.does.startsWith("pracuje") && s.kept === "Jeszcze" && s.turned === "id-Ada,,id-Bruno" && s.closed === 0, s);
  s = await page.run(`$("#say").requestSubmit(); await rest(); rig.set("id-Ada", "q2", { state: "unsent", why: "rate_limited" }); await rest(); const limited = now(); $(".again").click(); await rest(); return { limited: limited.log.slice(-2), ...now(), again: sent("openbot_say_again") }`);
  ok("what was not taken says why and can be sent again with the same number", s.limited[0].includes("limit zadań na godzinę") && s.again.length === 1 && s.again[0].request === "q2" && s.log.at(-1).includes("pracuje nad tym"), s);
  s = await page.run(`rig.refuse = "Nie ma połączenia"; text.value = "Ważne"; text.dispatchEvent(new Event("input")); press("Enter"); await rest(); const refused = { ...now(), text: text.value }; rig.refuse = null; $("#fresh").click(); await rest(); return { refused, ...now() }`);
  ok("a refused message comes back to the field, and a new conversation keeps what the agent still works on", s.refused.text === "Ważne" && s.refused.wrong === "Nie ma połączenia" && s.refused.fresh && s.log.length === 2 && s.log[0] === "mine: Jeszcze" && s.log[1].includes("pracuje nad tym") && !s.fresh, s);
  s = await page.run(`rig.set("id-Ada", "q2", { why: "refused" }); await rest(); const lost = now().log[1]; rig.set("id-Ada", "q2", { state: "done", why: null, answer: "Tak" }); await rest(); $("#fresh").click(); await rest(); return { lost, ...now() }`);
  ok("a refused key is not called work, and an answered conversation can be cleared", s.lost.includes("nie przyjmuje już klucza") && s.log.length === 1 && s.log[0].startsWith("empty"), s);
  s = await page.run(`fire("openbot", ${JSON.stringify(botOf())}); await rest(); return now()`); ok("without the server the conversation closes", !s.talk, s);
  await done(page); }
const long = { "id-Ada": { task: "r", unread: true, said: Array.from({ length: 14 }, (_, i) => ({ request: `o${i}`, text: `Pytanie numer ${i}, trochę dłuższe niż jeden wiersz okienka`, at: NOW - 90000 + i, state: "done", ended: NOW, answer: i % 3 ? "Odpowiedź.\n\n1. pierwsza\n2. druga z `kodem`" : null })) } };
for (const [name, extra, scheme] of [["dark", {}, "dark"], ["light", top, "light"]]) {
  const page = await open({ talks: long, about: "id-Ada", unread: ["id-Celina"] }, extra, scheme);
  let s = await page.run(`const l = $("#log"), f = $("#say").getBoundingClientRect(); return { ...now(), low: l.scrollHeight - l.scrollTop - l.clientHeight, more: l.scrollHeight > l.clientHeight, side: l.scrollWidth - l.clientWidth, inside: f.bottom <= document.body.getBoundingClientRect().bottom }`);
  ok(`a long conversation opened from the bar, ${name}`, s.talk && s.who === "Ada" && s.low < 2 && s.more && s.side === 0 && s.inside && s.log.some((one) => one.includes("bez odpowiedzi")), s); await sleep(300); await page.shot(`talk-long-${name}`);
  s = await page.run(`$("#back").click(); await rest(200); const news = $(".agent[data-id=id-Celina]"); const seen = [news.querySelector("em").textContent, news.querySelector(".bot-face").className]; return { seen, ...now() }`);
  ok(`an unseen answer is marked on the list, ${name}`, s.seen[0] === "nowa odpowiedź" && s.seen[1].includes("unread"), s); await sleep(300); await page.shot(`talk-list-${name}`); 
  s = await page.run(`const bruno = $(".agent[data-id=id-Bruno]"); bruno.focus(); bruno.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true })); const view = ${JSON.stringify(crew)}; view.agents[1].status = "ready"; fire("openbot", view); const kept = bruno.isConnected; dispatchEvent(new PointerEvent("pointerup")); await rest(); return { kept, after: bruno.isConnected, focus: document.activeElement?.dataset.id }`);
  ok(`a change does not take a pressed or focused agent away, ${name}`, s.kept && !s.after && s.focus === "id-Bruno", s); await done(page);
}
{ const page = await open({ about: "id-Bruno" }), s = await page.run(`press("Escape"); await rest(); return sent("close_popup").length`); ok("opened from a note, Escape closes the pop-up", s === 1, s); await done(page); }

/* ---- the chats of OpenBot itself, when the connection has the Chats permission ---- */
const HOUR = 3600, line = (id, by, words, ago) => ({ id, by, text: words, at: NOW - ago });
const lines = [line("m1", "person", "Sprawdź faktury z listopada", 30 * HOUR), line("m2", "agent", "Sprawdzam. **Dwie** są po terminie.\n\n- 14/11\n- 22/11 <img src=x onerror=alert(1)>", 30 * HOUR - 60), line("m3", "other", "Potrzebuję tej listy do raportu", 2 * HOUR), line("m4", "system", "Agent zaczął od nowa", 2 * HOUR - 30), line("m5", "person", "Wyślij przypomnienia", 300)];
const chat = (more = {}) => ({ lines, more: true, loading: false, trouble: null, ...more });
const lasts = { "id-Ada": { by: "agent", text: "Raport gotowy. Znalazłam trzy sprawy, które warto sprawdzić jeszcze dziś, a resztę opisałam w pliku.", at: NOW - 120 }, "id-Bruno": { by: "person", text: "Wyślij przypomnienia", at: NOW - 300 }, "id-Celina": { by: "agent", text: "Gotowe.", at: NOW - 80 * HOUR } };
for (const [name, extra, scheme] of [["dark", {}, "dark"], ["light", top, "light"]]) {
  const page = await open({ whole: { "id-Bruno": chat() } }, { openbot_chats: { allowed: true, lasts }, ...extra }, scheme);
  let s = await page.run(`return { last: [...document.querySelectorAll(".agent .last")].map((n) => n.innerText.replace(/\s+/g, " ")), inside: [...document.querySelectorAll(".agent .last")].every((n) => n.scrollWidth <= n.clientWidth), hint: $("#chats").checkVisibility() }`);
  ok(`the list shows who said what last, ${name}`, s.last.length === 3 && s.last[0].startsWith("Ty: Wyślij przypomnienia") && s.last[1].startsWith("Raport gotowy") && s.inside && !s.hint, s); await sleep(250); await page.shot(`talk-chats-list-${name}`);
  s = await page.run(`$(".agent[data-id=id-Bruno]").click(); await rest(120); const l = $("#log"); return { ...now(), low: l.scrollHeight - l.scrollTop - l.clientHeight, img: l.querySelectorAll("img").length, days: l.querySelectorAll(".day").length }`);
  ok(`the whole chat from OpenBot, ${name}`, s.log[0].startsWith("again older") && s.log[1].startsWith("day") && s.log.includes("mine: Wyślij przypomnienia") && s.log.some((one) => one.startsWith("answer other: Od innego agenta")) && s.log.includes("state: Agent zaczął od nowa") && s.log.at(-1) === "state going: Agent pracuje…" && s.days === 3 && !s.img && !s.fresh && s.low < 2, s); await sleep(250); await page.shot(`talk-chats-${name}`);
  if (name === "light") { await done(page); continue; }
  s = await page.run(`const l = $("#log"); text.value = "I jeszcze Nowak"; text.dispatchEvent(new Event("input")); press("Enter"); await rest(); const sending = now().log.at(-1); rig.set("id-Bruno", "q1", { state: "going" }); await rest(); const kept = now().log.slice(-2);
    rig.talks["id-Bruno"].said = []; rig.whole["id-Bruno"].lines.push({ id: "m6", by: "person", text: "I jeszcze Nowak", at: ${NOW} }, { id: "m7", by: "agent", text: "Wysłane.", at: ${NOW} }); fire("openbot-talk", "id-Bruno"); await rest(); return { sending, kept, log: now().log.slice(-3), low: l.scrollHeight - l.scrollTop - l.clientHeight }`);
  ok("what is written here becomes a part of that chat", s.sending === "state going: Wysyłam…" && s.kept[0] === "mine: I jeszcze Nowak" && s.log.join() === "mine: I jeszcze Nowak,answer agent: Wysłane.,state going: Agent pracuje…" && s.low < 2, s);
  s = await page.run(`const l = $("#log"); l.scrollTop = 0; await rest(); const mark = [...l.children].find((n) => n.innerText.startsWith("Sprawdź faktury")), at = mark.getBoundingClientRect().top; $(".older").click(); $(".older").click(); const wait = $(".older").textContent; await rest(200); const asked = sent("openbot_older"); const after = [...l.children].find((n) => n.innerText.startsWith("Sprawdź faktury")).getBoundingClientRect().top; return { asked, wait, at, after, more: Boolean($(".older")), ...now() }`);
  ok("earlier messages come above, and the one being read stays in its place", s.asked.length === 1 && s.asked[0].agent === "id-Bruno" && s.wait === "Pobieram…" && Math.abs(s.at - s.after) < 2 && !s.more && s.log[1] === "mine: Dawne pytanie 0", s);
  s = await page.run(`rig.whole["id-Bruno"].trouble = "away"; fire("openbot-talk", "id-Bruno"); await rest(); const away = now().log.at(-1); const view = ${JSON.stringify(crew)}; rig.whole["id-Bruno"].trouble = null; view.agents[1].status = "ready"; fire("openbot", view); fire("openbot-talk", ""); await rest(); return { away, last: now().log.at(-1) }`);
  ok("a break in the connection is told, and the end of work is seen", s.away.includes("spróbuje jeszcze raz") && s.last === "answer agent: Wysłane.", s);
  s = await page.run(`rig.whole["id-Ada"] = { lines: [], more: false, loading: true, trouble: null }; $("#back").click(); await rest(); $(".agent[data-id=id-Ada]").click(); await rest(); const loading = now().log; rig.whole["id-Ada"].loading = false; fire("openbot-talk", "id-Ada"); await rest(); return { loading, empty: now().log }`);
  ok("a chat that is coming and an empty one", s.loading.length === 1 && s.loading[0].includes("Pobieram rozmowę") && s.empty.length === 1 && s.empty[0].includes("Napisz pierwszą"), s); await done(page);
}
{ const page = await open({ allowed: false }, { openbot_chats: { allowed: false, lasts: {} } });
  let s = await page.run(`const list = { hint: $("#chats").checkVisibility(), far: $("#far").checkVisibility(), text: $("#chats").innerText }; $("#chats button").click(); await rest(); return { ...list, went: sent("widget_settings") }`);
  ok("without the permission the list says why there are no chats", s.hint && !s.far && s.text.includes("Chats") && s.went.length === 1 && s.went[0].widget === "openbot", s); await page.shot("talk-chats-hint");
  s = await page.run(`$(".agent[data-id=id-Ada]").click(); await rest(); return { ...now(), hint: Boolean($("#log .hint")) }`);
  ok("and so does the conversation, which works as before", s.hint && s.log.at(-1).includes("osobnym zadaniem"), s); await page.shot("talk-chats-hint-talk"); await done(page); }

/* ---- the notes ---- */
const note = (number, id, kind, words = null) => ({ number, id: `id-${id}`, name: id, kind, text: words });
for (const [name, extra, scheme] of [["dark", {}, "dark"], ["light", top, "light"]]) {
  const notes = [note(1, "Ada", "answer", "Raport gotowy. Znalazłam trzy sprawy, które warto sprawdzić jeszcze dziś, a resztę opisałam w pliku, żeby nic nie uciekło i dało się do tego wrócić."), note(2, "Bruno", "needsPerson"), note(3, "Celina", "finished")];
  const page = await look("openbot-notice.html", { openbot_notes: notes, openbot_faces: {}, ...extra }, "openbot-notice", 356, 350, scheme);
  let s = await page.run(`const all = [...document.querySelectorAll(".note")]; return { said: all.map((n) => n.querySelector(".words").textContent.slice(0, 20)), high: calls.filter(([n]) => n === "openbot_notes_shape").at(-1)[1].height, box: document.querySelector("#notes").offsetHeight, inside: all.every((n) => { const b = n.getBoundingClientRect(); return b.top >= 0 && b.bottom <= innerHeight && b.left >= 0 && b.right <= innerWidth; }), top: document.querySelector("#notes").getBoundingClientRect().top }`);
  ok(`notes, ${name}`, s.said.join("; ") === "Raport gotowy. Znala; Czeka na Ciebie w Op; Praca skończona" && s.high === s.box && s.inside && (name === "light" ? s.top === 10 : s.top > 10), s); await page.shot(`talk-notes-${name}`);
  s = await page.run(`document.querySelector(".note .open").click(); document.querySelectorAll(".shut")[1].click(); fire("openbot-notes", []); await new Promise((r) => setTimeout(r, 400)); return { there: calls.filter(([n]) => n === "openbot_show").every(([, { area }]) => area.width > 200 && area.height > 20 && area.x >= 0), show: calls.filter(([n]) => n === "openbot_show").map(([, a]) => a.agent).join(), gone: calls.filter(([n]) => n === "openbot_note_gone").map(([, a]) => a.number).join(), left: document.querySelectorAll(".note").length, high: calls.filter(([n]) => n === "openbot_notes_shape").at(-1)[1].height }`);
  ok(`a note opens the conversation and the last one hides the window, ${name}`, s.show === "id-Ada" && s.there && s.gone === "1,2" && s.left === 0 && s.high === 0, s); await done(page);
}

/* ---- pictures of agents ---- */
{ const page = await look("theme.css", { ...answers(all), openbot_state: crew, openbot_faces: {}, openbot_notices_state: true, openbot_face_pick: null }, "center-window", 748, 900); await page.send("Emulation.setFocusEmulationEnabled", { enabled: true });
  await page.go(`http://127.0.0.1:${PORT}/center.html`, 400);
  let s = await page.run(`const rest = (ms) => new Promise((r) => setTimeout(r, ms)); document.querySelectorAll(".section")[2].click(); await rest(350); [...document.querySelectorAll('[role="tab"]')].find((n) => n.textContent.trim() === "OpenBot" && n.checkVisibility()).click(); await rest(350); const look = document.querySelector(".faces-look"); look.scrollIntoView({ block: "end" });
    return { seen: look.checkVisibility(), names: [...document.querySelectorAll(".face-pick")].map((n) => n.innerText.trim()).join(), chosen: document.querySelector('.face-pick[aria-checked="true"]').innerText.trim(), back: look.querySelectorAll(".faces-acts button")[1].checkVisibility(), notes: document.querySelector('[aria-label="Karteczki od agentów"]').checked }`);
  ok("Dockyard Center shows the agents and the switch of notes", s.seen && s.names === "Ada,Bruno,Celina" && s.chosen === "Ada" && !s.back && s.notes, s);
  s = await page.run(`const rest = (ms) => new Promise((r) => setTimeout(r, ms)), draw = (paint) => new Promise((r) => { const c = Object.assign(document.createElement("canvas"), { width: 300, height: 200 }); paint(c.getContext("2d")); c.toBlob(r, "image/png"); });
    const paste = async (blob) => { const data = new DataTransfer(); data.items.add(new File([blob], "a.png", { type: "image/png" })); dispatchEvent(new ClipboardEvent("paste", { clipboardData: data })); await rest(250); const [, args] = calls.filter(([n]) => n === "openbot_face").at(-1); const image = new Image(); image.src = args.image; await image.decode(); const c = Object.assign(document.createElement("canvas"), { width: 96, height: 96 }), pen = c.getContext("2d", { willReadFrequently: true }); pen.drawImage(image, 0, 0); return { id: args.id, size: image.naturalWidth, corner: pen.getImageData(1, 1, 1, 1).data[3], middle: [...pen.getImageData(48, 48, 1, 1).data], edge: pen.getImageData(48, 3, 1, 1).data[3], hole: [...pen.getImageData(48, 60, 1, 1).data] }; };
    document.querySelectorAll(".face-pick")[1].click();
    const plain = await paste(await draw((p) => { p.fillStyle = "#1c1c1e"; p.fillRect(0, 0, 300, 200); p.fillStyle = "#e08a4f"; p.beginPath(); p.arc(190, 90, 50, 0, 7); p.fill(); p.fillStyle = "#1c1c1e"; p.fillRect(180, 95, 20, 12); }));
    const photo = await paste(await draw((p) => { const g = p.createLinearGradient(0, 0, 300, 200); g.addColorStop(0, "#f00"); g.addColorStop(1, "#00f"); p.fillStyle = g; p.fillRect(0, 0, 300, 200); }));
    fire("openbot-faces"); return { plain, photo }`);
  ok("a pasted screenshot loses its plain background, but not the eyes", s.plain.id === "id-Bruno" && s.plain.size === 96 && s.plain.corner === 0 && s.plain.edge > 200 && s.plain.middle.slice(0, 3).every((v, i) => Math.abs(v - [224, 138, 79][i]) < 12) && s.plain.hole[3] === 255 && s.plain.hole[0] < 60, s.plain);
  ok("a photograph is only rounded", s.photo.corner === 0 && s.photo.middle[3] === 255 && s.photo.edge === 255, s.photo);
  await page.shot("talk-center-faces");
  // "Choose a file" asks the program: it keeps a picture with layers by itself, and gives back a plain one to be cut out here.
  s = await page.run(`const rest = (ms) => new Promise((r) => setTimeout(r, ms)), saved = () => calls.filter(([n]) => n === "openbot_face").length, [pick] = document.querySelectorAll(".faces-acts button"), before = saved(); document.querySelectorAll(".face-pick")[2].click();
    pick.focus(); pick.click(); pick.click(); await rest(120); const alive = saved() - before; const c = Object.assign(document.createElement("canvas"), { width: 64, height: 64 }), pen = c.getContext("2d"); pen.fillStyle = "#e08a4f"; pen.fillRect(8, 8, 48, 48); answers.openbot_face_pick = c.toDataURL("image/png").split(",")[1];
    pick.click(); document.querySelectorAll(".face-pick")[0].click(); await rest(300); return { asked: calls.filter(([n]) => n === "openbot_face_pick").map(([, a]) => a.id).join(), alive, plain: saved() - before, last: calls.filter(([n]) => n === "openbot_face").at(-1)[1], off: pick.ariaDisabled }`);
  ok("a chosen file goes through the program, for the agent that was chosen then", s.asked === "id-Celina,id-Celina" && s.alive === 0 && s.plain === 1 && s.last.id === "id-Celina" && s.last.image.startsWith("data:image/png;base64,") && s.off !== "true", s); await done(page); }

/* ---- a folder with pictures for everyone ---- */
for (const scheme of ["dark", "light"]) {
  const picture = (color) => "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="12" fill="${color}"/></svg>`), dealt = { "id-Ada": picture("#8b5cf6"), "id-Bruno": picture("#38a3f1"), "id-Celina": picture("#e0559b") };
  const page = await look("theme.css", { ...answers(all), openbot_state: crew, openbot_folder_pick: null, openbot_folder_drop: null }, "center-window", 748, 900, scheme); await page.send("Emulation.setFocusEmulationEnabled", { enabled: true });
  await page.go(`http://127.0.0.1:${PORT}/center.html`, 400);
  const see = `({ title: folder.querySelector("small").textContent, buttons: [...folder.querySelectorAll("button")].filter((n) => n.checkVisibility()).map((n) => n.textContent).join(), pictures: document.querySelectorAll(".face-pick img").length, remove: document.querySelectorAll(".faces-acts button")[1].checkVisibility(), focus: document.activeElement.textContent.trim().slice(0, 20), inside: [...folder.querySelectorAll("button, small")].filter((n) => n.checkVisibility()).every((n) => { const b = n.getBoundingClientRect(), a = folder.getBoundingClientRect(); return b.left >= a.left && b.right <= a.right; }) })`;
  const s = await page.run(`window.rest = (ms) => new Promise((r) => setTimeout(r, ms)); document.querySelectorAll(".section")[2].click(); await rest(350); [...document.querySelectorAll('[role="tab"]')].find((n) => n.textContent.trim() === "OpenBot" && n.checkVisibility()).click(); await rest(350); window.folder = document.querySelector(".faces-folder").closest(".card"); const none = ${see};
    const [drop, choose] = folder.querySelectorAll("button"); choose.focus(); choose.click(); choose.click(); const asked = calls.filter(([n]) => n === "openbot_folder_pick").length;
    Object.assign(answers, { openbot_folder: { name: "Moje postacie", path: "C:\\\\Obrazy\\\\Moje postacie", count: 120 }, openbot_faces: ${JSON.stringify(dealt)} }); fire("openbot-faces"); await rest(200); const some = ${see};
    answers.openbot_faces_own = ["id-Ada"]; fire("openbot-faces"); await rest(200); const own = ${see}; document.querySelectorAll(".face-pick")[1].click(); await rest(50); const other = ${see}; await rest(50); folder.scrollIntoView({ block: "center" }); return { none, asked, some, own, other }`);
  await page.shot(`talk-center-folder-${scheme}`);
  const gone = await page.run(`answers.openbot_folder = null; answers.openbot_faces = {}; answers.openbot_faces_own = []; const drop = folder.querySelector("button"); drop.focus(); drop.click(); fire("openbot-faces"); await rest(200); return ${see}`);
  ok(`a folder gives everyone a picture, ${scheme}`, s.none.buttons === "Wybierz folder" && !s.none.pictures && s.asked === 1 && s.some.title === "Moje postacie, obrazki: 120" && s.some.buttons === "Nie używaj,Zmień" && s.some.pictures === 3 && !s.some.remove && s.own.remove && !s.other.remove && [s.none, s.some, s.own].every((n) => n.inside), s);
  ok(`and without the folder the drawings are back, ${scheme}`, gone.buttons === "Wybierz folder" && !gone.pictures && gone.focus === "Wybierz folder", gone);
  // The folder can be changed also when OpenBot is off and nobody is seen, and without both there is nothing to show.
  const empty = await page.run(`const group = folder.closest(".group"), look = () => ({ group: group.checkVisibility(), pick: document.querySelector(".faces-acts").checkVisibility(), buttons: ${see}.buttons });
    fire("openbot", { ...answers.openbot_state, agents: [] }); await rest(100); const none = look(); answers.openbot_folder = { name: "Moje postacie", path: "C:\\\\Obrazy", count: 120 }; fire("openbot-faces"); await rest(200); return { none, some: look() }`);
  ok(`the folder can be changed when nobody is seen, ${scheme}`, !empty.none.group && empty.some.group && !empty.some.pick && empty.some.buttons === "Nie używaj,Zmień", empty); await done(page);
}

console.log(logs); if (logs.length) process.exitCode = 1;
end();
