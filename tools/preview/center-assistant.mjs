// The assistant's settings in Dockyard Center: what each one sends, refusals, a sign-in and a download that go on without the page, and both Centers at once.
import { end, sleep } from "./preview.mjs";
import { all, centre, helper, programs } from "./computer.mjs";

const ok = (what, fine, seen = "") => {
  console.log(fine ? "ok  " : "BAD ", what, fine ? "" : JSON.stringify(seen));
  if (!fine) process.exitCode = 1;
};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const logs = [];
const TOOLS = `const box = document.getElementById("page"), shown = (node) => Boolean(node?.checkVisibility()), rest = (ms = 60) => new Promise((r) => setTimeout(r, ms));
  const card = (name) => [...box.querySelectorAll(".card")].find((node) => shown(node) && node.querySelector("b")?.textContent.startsWith(name)), input = (name) => card(name).querySelector("input, .choice-button");
  const button = (name) => [...box.querySelectorAll("button")].find((node) => shown(node) && node.textContent === name), small = (name) => card(name)?.querySelector("small").textContent, note = () => document.getElementById("note").textContent;
  const sent = (name) => calls.filter(([one]) => one === name).map(([, args]) => args), put = (node, value) => { node.value = value; node.dispatchEvent(new Event("change", { bubbles: true })); };
  const problem = () => box.querySelector(".tip.fault").textContent;`;
/** Opens the window on the assistant's section. */
async function open({ section = 5, ...more } = {}) {
  const P = await centre(undefined, more);
  if (section !== null) await P.run(`document.querySelectorAll(".section")[${section}].click(); await new Promise((r) => setTimeout(r, 400))`);
  // The rest of the section comes with its own file, and a busy computer needs longer for it.
  await P.run(`const here = document.querySelector(".section[aria-current]")?.textContent === "Asystent"; for (let i = 0; here && i < 160 && !document.querySelector("#page .pair"); i++) await new Promise((r) => setTimeout(r, 50)); await new Promise((r) => setTimeout(r, 100))`);
  logs.push(P.log);
  return { ...P, run: (code) => P.run(TOOLS + code) };
}
/** The page was destroyed and made again: only the program's state and the notes are left. */
const again = async (P, more = {}) => open({ section: null, assistant: await P.run(`return structuredClone(helperRig)`), ...more });

{ // ---- the page costs nothing until somebody comes ----
  const P = await open({ section: 1 });
  const loaded = `performance.getEntriesByType("resource").filter(({ name }) => name.includes("center-assistant")).length`;
  const cold = await P.run(`return [${loaded}, sent("agent_accounts").length, sent("voice_state").length]`);
  ok("the section is not loaded before the first visit", same(cold, [0, 0, 0]), cold);
  const warm = await P.run(`document.querySelectorAll(".section")[5].click(); await rest(400); return [${loaded}, sent("agent_accounts").length, sent("voice_state").length, sent("agent_connections").length]`);
  ok("the first visit loads it and asks once", same(warm, [2, 1, 1, 1]), warm);
  const count = `["agent_accounts", "voice_state", "agent_connections", "agent_state", "agent_login"].reduce((sum, name) => sum + sent(name).length, 0)`;
  const quiet = await P.run(`minimise(); await rest(); const before = ${count}; for (const kind of ["accounts", "trouble", "voice-over", "login"]) fire("assistant", { kind }); fire("parts", { ...(await __TAURI__.core.invoke("center_state")) }); await rest(200); return ${count} - before`);
  ok("minimised, it asks about nothing", quiet === 0, quiet);
  const back = await P.run(`const before = sent("agent_accounts").length; restore(); await rest(300); return [sent("agent_accounts").length - before, sent("left_note").length >= 0 && document.getElementById("title").textContent]`);
  ok("back on the screen, it asks once more", same(back, [1, "Asystent"]), back);
}

{ // ---- every setting ----
  const P = await open();
  const start = await P.run(`return { account: input("ktos@").checked, out: input("Konto 3").disabled, about: [small("ktos@"), small("drugie"), small("Konto 3")], model: input("Zrównoważony").checked, consent: input("Tylko przy").checked, others: input("Pozwól").checked, engine: input("OpenAI").checked, wake: input("Reaguj").checked, phrase: input("Hasło").value, voices: [...input("Głos").options].map((o) => o.text), links: [small("Claude Code"), small("Aplikacja Claude")] }`);
  ok("shows what the program says", same(start, { account: true, out: true, about: ["Max · Przykładowa firma · to samo co w Claude Code", "Console, płatne za użycie", "Wylogowane"], model: true, consent: true, others: false, engine: true, wake: true, phrase: "Hej asystencie", voices: ["Marin", "Cedar"], links: ["Połączono", "Nie połączono"] }), start);
  const options = await P.run(`for (const name of ["Najmądrzejszy", "Najszybszy", "Częściej", "Nigdy", "Tylko przy", "Pozwól"]) { input(name).click(); await rest(30); } return sent("agent_set").map(({ options: o }) => [o.model, o.ask_first, o.trust_basic, o.allow_others].join())`);
  ok("model, consent and other apps", same(options, ["opus,true,true,false", "haiku,true,true,false", "haiku,true,false,false", "haiku,false,false,false", "haiku,true,true,false", "haiku,true,true,true"]), options);
  const accounts = await P.run(`input("drugie").click(); await rest(); const now = input("drugie").checked; card("Konto 3").querySelector("button").click(); await rest(); return [sent("agent_use_account"), now, sent("agent_forget_account"), Boolean(card("Konto 3"))]`);
  ok("choosing and removing an account", same(accounts, [[{ name: "2" }], true, [{ name: "3" }], false]), accounts);
  const voice = await P.run(`const last = () => sent("voice_set").at(-1).options, seen = [];
    input("Reaguj").click(); await rest(); seen.push(last().wake); put(input("Głos"), "cedar"); await rest(); seen.push(last().live_voice);
    input("Hasło").value = " Hej domku "; input("Hasło").dispatchEvent(new Event("input")); input("Hasło").dispatchEvent(new Event("blur")); await rest(); seen.push(last().phrase);
    const hints = () => [...box.querySelectorAll(".tip")].filter(shown).map((node) => node.textContent).join(" "); seen.push(hints().includes("trafiają do OpenAI"), hints().includes("Nagrania zostają"));
    input("Na tym komputerze").click(); await rest(); seen.push(last().engine, hints().includes("trafiają do OpenAI"), hints().includes("Nagrania zostają"), [...input("Głos").options].map((o) => o.text).join());
    put(input("Głos"), "Microsoft David"); await rest(); seen.push(last().voice); input("Czytaj").click(); await rest(); seen.push(last().read); return seen`);
  ok("the voice", same(voice, [false, "cedar", "Hej domku", true, false, "local", false, true, "Paulina, polski,David, angielski", "Microsoft David", true]), voice);
  await P.shot("ca-local");
  const files = await P.run(`button("Usuń pliki").click(); await rest(); return [sent("voice_remove").length, shown(card("Hasło")), shown(card("Reaguj")), Boolean(button("Pobierz i włącz")), card("Rozpoznawanie").querySelector(".notes").textContent]`);
  ok("removing the files", same(files.slice(0, 4), [1, false, false, true]) && files[4].includes("huggingface.co") && files[4].includes("487 MB") && files[4].includes("1240 MB"), files);
  const links = await P.run(`button("Połącz").click(); await rest(); const on = input("Pozwól").checked; button("Rozłącz").click(); await rest(); return [sent("agent_connect"), on, small("Claude Code"), small("Aplikacja Claude")]`);
  ok("connecting other apps", same(links, [[{ app: "desktop", on: true }, { app: "code", on: false }], true, "Nie połączono", "Połączono"]), links);
}

{ // ---- refusals go back and say why ----
  const P = await open();
  const said = await P.run(`const seen = [], deny = (name) => (window.deny = { [name]: name + " refused" });
    deny("agent_set"); input("Najmądrzejszy").click(); await rest(); seen.push([input("Zrównoważony").checked, note()]);
    deny("agent_use_account"); input("drugie").click(); await rest(); seen.push([input("ktos@").checked, note()]);
    deny("agent_connect"); button("Połącz").click(); await rest(); seen.push([Boolean(button("Połącz")) && !button("Połącz").disabled, note()]);
    deny("voice_set"); input("Reaguj").click(); await rest(); seen.push([input("Reaguj").checked, problem()]);
    input("Na tym komputerze").click(); await rest(); seen.push([input("OpenAI").checked, problem()]);
    input("Hasło").value = "x"; input("Hasło").dispatchEvent(new Event("input")); input("Hasło").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" })); await rest(); seen.push([input("Hasło").value === "Hej asystencie", document.getElementById("phrase-problem").textContent]);
    deny("voice_remove"); button("Usuń pliki").click(); await rest(); seen.push([Boolean(button("Usuń pliki")), problem()]); return seen`);
  ok("each one", said.every(([fine]) => fine) && same(said.map(([, why]) => why), ["agent_set refused", "agent_use_account refused", "agent_connect refused", "voice_set refused", "voice_set refused", "voice_set refused", "voice_remove refused"]), said);
  await P.shot("ca-refused");
  const kept = await P.run(`window.deny = { agent_connect: "Nie ma pliku." }; button("Połącz").click(); await rest(); minimise(); restore(); await rest(200); const after = note(); window.deny = {}; document.querySelectorAll(".section")[6].click(); await rest(); document.querySelectorAll(".section")[5].click(); await rest(200); return [after, note(), problem()]`);
  ok("the reason waits for the person and goes away with another section", same(kept, ["Nie ma pliku.", "", ""]), kept);
  const live = await P.run(`fire("assistant", { kind: "voice", problem: "Brak mikrofonu" }); const mic = problem(); fire("assistant", { kind: "voice", problem: null }); fire("assistant", { kind: "voice-live", ready: false, problem: "Zaloguj się w Codexie.", login: true, voices: ["marin"] }); return [mic, problem(), small("OpenAI"), card("OpenAI").querySelector("small").matches(".wrong")]`);
  ok("trouble with the microphone and with Codex", same(live, ["Brak mikrofonu", "", "Zaloguj się w Codexie.", true]), live);
}

{ // ---- a sign-in goes on in the browser, so the window is minimised or closed in the middle ----
  const P = await open();
  const LINK = "https://claude.ai/oauth/authorize?a=1";
  const going = await P.run(`Object.defineProperty(navigator, "clipboard", { value: { writeText: async (text) => (window.copied = text) } });
    button("Zaloguj inne konto").click(); await rest(); const early = button("Kopiuj link").disabled; helperRig.login.link = "${LINK}"; fire("assistant", { kind: "login", on: true, link: "${LINK}" }); button("Kopiuj link").click(); await rest();
    return [sent("agent_add_account"), early, window.copied, Boolean(button("Skopiowano")), Boolean(button("Zaloguj inne konto"))]`);
  ok("the sign-in shows its link", same(going, [[{ console: false }], true, LINK, true, false]), going);
  await P.shot("ca-login");
  await P.run(`minimise()`);
  const Q = await again(P);
  const back = await Q.run(`return [document.querySelector(".section[aria-current]").textContent, shown(card("Dokończ logowanie")), Boolean(button("Kopiuj link")) && !button("Kopiuj link").disabled, Boolean(button("Zaloguj inne konto"))]`);
  ok("a new page finds the same section and the sign-in", same(back, ["Asystent", true, true, false]), back);
  const told = await Q.run(`helperRig.login = { on: false, link: null }; fire("assistant", { kind: "login", on: false, link: null }); await __TAURI__.core.invoke("leave_note", { note: { trouble: "Strona wygasła." } }); fire("assistant", { kind: "trouble" }); await rest(); return [note(), Boolean(button("Zaloguj inne konto"))]`);
  ok("and hears why it failed, although another page began it", same(told, ["Strona wygasła.", true]), told);
  const over = await P.run(`signed("Logowanie się nie udało. Spróbuj jeszcze raz."); await rest(); const hidden = note(); restore(); await rest(250); return [hidden, note(), shown(card("Dokończ logowanie")), Boolean(button("Zaloguj inne konto"))]`);
  ok("a failure that came while closed is there after opening", same(over, ["", "Logowanie się nie udało. Spróbuj jeszcze raz.", false, true]), over);
  const R = await again(P);
  const late = await R.run(`return [document.querySelector(".section[aria-current]").textContent, note()]`);
  ok("also for a new page", same(late, ["Asystent", "Logowanie się nie udało. Spróbuj jeszcze raz."]), late);
  const fine = await P.run(`button("Konto Console (płatne za użycie)").click(); await rest(); const cleared = note(); signed(null, "nowe@example.com"); await rest(200); return [cleared, sent("agent_add_account").at(-1), input("nowe@").checked, note()]`);
  ok("the next one works and becomes the current account", same(fine, ["", { console: true }, true, ""]), fine);
  const stopped = await P.run(`button("Zaloguj inne konto").click(); await rest(); button("Anuluj").click(); await rest(200); return [sent("agent_cancel_login").length, note(), Boolean(button("Zaloguj inne konto"))]`);
  ok("cancelling says nothing", same(stopped, [1, "", true]), stopped);
}

{ // ---- news while somebody stands in a field, and answers that come late ----
  const P = await open();
  const phrase = await P.run(`input("Hasło").focus(); helperRig.voice.options.phrase = "Hej domku"; fire("assistant", { kind: "voice-over" }); await rest(); const seen = input("Hasło").value; input("Hasło").blur(); await rest(); return [seen, sent("voice_set").length, helperRig.voice.options.phrase]`);
  ok("standing in the field does not bring back an old phrase", same(phrase, ["Hej domku", 0, "Hej domku"]), phrase);
  await P.send("Page.addScriptToEvaluateOnNewDocument", { source: `{ const { core } = __TAURI__, invoke = core.invoke; window.lag = {}; core.invoke = async (name, args) => { const answer = await invoke(name, args); if (lag[name]) await new Promise((r) => setTimeout(r, lag[name])); return answer; }; }` });
  await P.go(null, 700);
  await P.run(`document.querySelectorAll(".section")[5].click(); await rest(400)`);
  const late = await P.run(`lag = { agent_state: 300, voice_state: 300 }; minimise(); restore(); await rest(100); input("Częściej").click(); const wake = !input("Reaguj").checked; input("Reaguj").click(); await rest(500);
    return [input("Częściej").checked, helperRig.options.trust_basic, input("Reaguj").checked === wake, helperRig.voice.options.wake === wake, sent("agent_state").length > 1]`);
  ok("an answer from before a click does not undo it", same(late, [true, false, true, true, true]), late);
}

{ // ---- the download of speech recognition ----
  const P = await open({ assistant: helper({ voice: { installed: false, options: { wake: false } } }) });
  await P.shot("ca-download");
  const going = await P.run(`button("Pobierz i włącz").click(); await rest(); const first = small("Rozpoznawanie"); fire("assistant", { kind: "voice-load", stage: "downloading", done: 200, total: 400 }); helperRig.voice.loading = { stage: "downloading", done: 200, total: 400 };
    return [first, small("Rozpoznawanie"), card("Rozpoznawanie").querySelector("[role=progressbar]").ariaValueNow, Boolean(button("Anuluj")), document.activeElement?.textContent]`);
  ok("shows how far it is", same(going, ["Pobieram 0%", "Pobieram 50%", "50", true, going[4]]), going);
  await P.shot("ca-downloading");
  const Q = await again(P);
  const back = await Q.run(`return [small("Rozpoznawanie"), Boolean(button("Anuluj"))]`);
  ok("a new page finds it going", same(back, ["Pobieram 50%", true]), back);
  const failed = await P.run(`minimise(); loaded("Brak miejsca na dysku."); await rest(); restore(); await rest(250); return [problem(), Boolean(button("Pobierz i włącz"))]`);
  ok("a failure that came while closed is there after opening", same(failed, ["Brak miejsca na dysku.", true]), failed);
  const done = await P.run(`button("Pobierz i włącz").click(); await rest(); loaded(null, true); await rest(200); return [problem(), input("Reaguj").checked, input("Hasło").value, Boolean(button("Usuń pliki"))]`);
  ok("afterwards the phrase works", same(done, ["", true, "Hej asystencie", true]), done);
  const stop = await Q.run(`button("Anuluj").click(); await rest(); return [sent("voice_cancel").length, small("Rozpoznawanie")]`);
  ok("it can be cancelled from the other page", same(stop, [1, "Jeszcze niepobrane"]), stop);
}

{ // ---- turned off, and what the assistant's window asks for ----
  const P = await open({ parts: { ...all, assistant: false } });
  const off = await P.run(`return { groups: [...box.querySelectorAll(".group > h2")].filter(shown).map((node) => node.textContent), tips: [...box.querySelectorAll(".tip")].filter(shown).map((node) => node.textContent), asked: sent("agent_accounts").length + sent("voice_state").length }`);
  ok("turned off, only its switch and one sentence", off.groups.length === 1 && off.tips.length === 1 && off.tips[0].length < 70 && off.asked === 0, off);
  await P.shot("ca-off");
  const on = await P.run(`input("Asystent").click(); fire("parts", { ...(await __TAURI__.core.invoke("center_state")), assistant: true }); await rest(300); return [sent("center_set"), sent("agent_accounts").length, shown(card("Najszybszy"))]`);
  ok("turned on, the rest comes", same(on, [[{ part: "assistant", on: true }], 1, true]), on);

  await P.send("Emulation.setDeviceMetricsOverride", { width: 1096, height: 430, deviceScaleFactor: 1, mobile: false });
  const at = await P.run(`document.querySelectorAll(".section")[2].click(); await rest(); await __TAURI__.core.invoke("leave_note", { note: { at: "voice" } }); fire("center-section", 5); await rest(400); const group = [...box.querySelectorAll(".group")].find((node) => node.textContent.startsWith("Rozmowa głosowa")); return { title: document.getElementById("title").textContent, top: Math.round(group.getBoundingClientRect().top - box.getBoundingClientRect().top), focus: document.activeElement === group, left: helperRig.note.at }`);
  ok("asked for the voice, it goes straight there", at.title === "Asystent" && Math.abs(at.top) < 30 && at.focus && at.left === null, at);
}

{ // ---- Claude Code that is not here can be installed ----
  const gone = (more = {}) => JSON.stringify(programs({ claude: { there: false, can: false, ...more } }));
  const P = await open({ more: { install_state: JSON.parse(gone()) }, assistant: helper({ links: [{ app: "code", name: "Claude Code", installed: false, connected: false, detail: "Nie znaleziono." }, { app: "desktop", name: "Aplikacja Claude", installed: true, connected: false, detail: "" }] }) });
  const terms = () => P.run(`return [...box.querySelectorAll(".tip")].some((n) => shown(n) && n.textContent.includes("zgadzasz się na warunki"))`);
  const line = () => P.run(`const n = card("Claude Code"); return [n.querySelector("small").textContent, n.querySelector("button").textContent, n.querySelector(".install:not([hidden]) p")?.textContent ?? ""]`);
  ok("the terms can be seen next to the button", same(await line(), ["Nie znaleziono.", "Zainstaluj", ""]) && (await terms()), await line());
  await P.run(`fire("install", ${gone({ trouble: "Nie ma internetu." })})`); ok("a failure says why", same(await line(), ["Nie znaleziono.", "Spróbuj ponownie", "Nie ma internetu."]), await line());
  await P.run(`card("Aplikacja Claude").querySelector("button").click(); await rest(200)`); ok("and stays when the rows are made again", same(await line(), ["Nie znaleziono.", "Spróbuj ponownie", "Nie ma internetu."]), await line());
  await P.run(`card("Claude Code").scrollIntoView({ block: "center" })`); await P.shot("ca-install");
  await P.run(`fire("install", ${gone({ busy: true })})`); ok("it does not stay next to a new try", same((await line()).slice(0, 2), ["Nie znaleziono.", "Instaluję…"]), await line());
  await P.run(`helperRig.links[0].installed = true; fire("install", ${JSON.stringify(programs())}); await rest(150)`); ok("once installed it can be connected", (await line())[1] === "Połącz" && !(await terms()), await line());
}

{ // ---- light, and long names ----
  const P = await open({ scheme: "light", assistant: helper({ accounts: [{ name: "", email: "bardzo.dlugi.adres.konta.asystenta@przykladowa-organizacja.example.com", organization: "Przykładowa organizacja o długiej nazwie", plan: "enterprise", logged_in: true, current: true }, { name: "2", email: "drugi.bardzo.dlugi.adres@przykladowa-organizacja.example.com", organization: null, plan: null, logged_in: true, current: false }], links: [{ app: "code", name: "Claude Code", installed: false, connected: false, detail: "" }, { app: "desktop", name: "Aplikacja Claude", installed: true, connected: false, detail: "Podłączony jest inny plik programu. Połącz ponownie." }] }) });
  const out = await P.run(`return [...box.querySelectorAll(".card *")].filter((node) => shown(node) && !node.closest("svg, .gauge") && node.getBoundingClientRect().right > node.closest(".card").getBoundingClientRect().right).map((node) => node.textContent)`);
  ok("long names stay inside", !out.length && (await P.run(`const n = card("Claude Code").querySelector("button"); return n.hidden || n.textContent === "Zainstaluj"`)), out);
  await P.shot("ca-light-long");
  await P.run(`box.scrollTop = 9999; await rest(100)`);
  await P.shot("ca-light-end");
}

console.log(logs.flat().filter((line) => !line.includes("favicon")));
end();
