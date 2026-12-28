// The music pop-up: shuffle and repeat, the volume of the player alone, the wheel over the cover and what Aeri needs.
// `node tools/preview/music.mjs looks` or `clicks` runs one half.
import { look, end, style } from "./preview.mjs";
const top = { look: { style: style("macos"), docked: true, explorer: "columns" } };
let bad = 0;
const ok = (what, right, seen) => { if (!right) bad++; console.log(right ? "ok  " : "BAD ", what, JSON.stringify(seen)); };
const picture = (back, front) => "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><rect width="9" height="9" fill="${back}"/><circle cx="4.5" cy="4.5" r="3" fill="${front}"/></svg>`);
const covers = { white: picture("#fff", "#f1f1ee"), black: picture("#050507", "#16161c"), usual: picture("#4a7f86", "#e0b36a") };
const long = { title: "Bardzo długi tytuł przykładowego utworu, który nie mieści się w okienku", artist: "Zespół o wyjątkowo długiej nazwie i jego goście", album: "Płyta" };
const song = { id: "ytm-rs.exe", title: "Przykładowy utwór", artist: "Ktoś", album: "Płyta", source: "aeri", playing: true, position: 61000, duration: 215000, rate: 1, can: { play: true, pause: true, next: true, previous: true, seek: true }, cover: "c1" };
const both = { shuffle: true, repeat: true }, none = { shuffle: false, repeat: false };
const modes = (shuffle, repeat, remote = "ready", can = both) => ({ id: song.id, can, shuffle, repeat, remote });
const nothing = (remote) => modes(null, null, remote, none);
const logs = [], part = process.argv[2]; // one of them only, so that both can go at once and each fits in the time
const looks = !part || part === "looks", clicks = !part || part === "clicks";
const open = async (now, volume, { scheme = "dark", cover = "usual", track = song, extra = {} } = {}) => {
  const M = await look("music.html", { current_popup: "music", music_state: { place: "aeri", others: true, player: true, track }, music_cover: covers[cover], music_volume: volume, music_modes: now, popup_corner: [300, 0], ...extra }, "music", 336, 660, scheme);
  await M.run(`window.$ = (id) => document.getElementById(id); window.at = (level, muted = false, player = "ytm-rs.exe") => ({ player, level, muted }); window.rest = (ms) => new Promise((r) => setTimeout(r, ms)); window.sent = (name) => calls.filter(([n]) => n === name).map(([, a]) => a); window.wheel = (n, by) => { const e = new WheelEvent("wheel", { deltaY: -by, wheelDeltaY: by, bubbles: true, cancelable: true }); Object.defineProperty(e, "wheelDeltaY", { value: by }); n.dispatchEvent(e); return e.defaultPrevented; };
    window.seen = () => { const b = document.body.getBoundingClientRect(), place = (n) => n.getBoundingClientRect(), on = (id) => $(id).offsetWidth > 0;
      const keys = [...$("keys").children].filter((n) => n.offsetWidth), k = place($("keys")), lines = [...document.querySelectorAll("header, #cover, #names, #line, #keys, #volume, #switch, #windows, #fault")].filter((n) => n.offsetWidth).map(place);
      return { keys: keys.map((n) => n.id).join(), off: Math.round((place(keys[0]).left + place(keys.at(-1)).right - k.left - k.right) / 2), shuffle: $("shuffle").ariaPressed, repeat: [$("repeat").ariaPressed, $("repeat").dataset.mode], volume: on("volume"), hint: on("switch") ? $("switch").textContent.trim() : "", trouble: $("trouble").textContent, cover: [Math.round(place($("cover")).width), Math.round(place($("cover")).height)],
        fits: document.body.scrollHeight <= document.body.clientHeight && document.documentElement.scrollHeight <= innerHeight && b.top >= 10 && b.bottom <= innerHeight - 10 && lines.every((l, i) => !i || l.top >= lines[i - 1].bottom - 1) && lines.every((l) => l.left >= b.left && l.right <= b.right && l.bottom <= b.bottom) }; }; await rest(450);`);
  return { ...M, async done() { logs.push(...M.log); await M.close(); } };
};
const at = (level, muted = false, player = song.id) => ({ player, level, muted }), loud = at(40);

// Every state in both looks and both themes.
if (looks) for (const [edge, extra] of [["bottom", {}], ["top", top]]) for (const scheme of ["dark", "light"]) {
  const M = await open(modes(true, "all"), loud, { scheme, extra, track: { ...song, ...long } });
  const all = await M.run("return seen()");
  ok(`everything on, ${scheme}, bar at the ${edge}`, all.keys === "shuffle,previous,toggle,next,repeat" && !all.off && all.shuffle === "true" && all.repeat.join() === "true,all" && all.volume && !all.hint && all.fits && all.cover[0] > 250 && all.cover[0] === all.cover[1], all);
  await M.shot(`music-on-${scheme}-${edge}`);
  const once = await M.run(`fire("music-modes", ${JSON.stringify(modes(false, "one"))}); await rest(300); return [$("shuffle").ariaPressed, $("repeat").ariaPressed, +getComputedStyle(document.querySelector(".once")).opacity, getComputedStyle($("shuffle"), "::after").scale, getComputedStyle($("repeat"), "::after").scale]`);
  ok(`the same track again, ${scheme}, bar at the ${edge}`, once.join() === "false,true,1,0,1", once); await M.shot(`music-one-${scheme}-${edge}`);
  const off = await M.run(`fire("music-modes", ${JSON.stringify(nothing("off"))}); await rest(300); return seen()`);
  ok(`Aeri with the switch off, ${scheme}, bar at the ${edge}`, off.keys === "previous,toggle,next" && !off.off && off.hint.includes("Stream Deck") && off.fits && off.cover[0] > 190, off); await M.shot(`music-off-${scheme}-${edge}`);
  const worst = await M.run(`window.refuse = { music_press: "Odtwarzacz nie odpowiada. Sprawdź, czy nadal działa, i spróbuj jeszcze raz." }; $("toggle").click(); await rest(200); return seen()`);
  ok(`the longest texts still fit, ${scheme}, bar at the ${edge}`, worst.fits && worst.trouble && worst.hint, worst); await M.shot(`music-worst-${scheme}-${edge}`);
  await M.done();
}

// What the player cannot do is not there.
if (looks) {
  const M = await open(nothing(null), null);
  const bare = await M.run("return seen()"); ok("a player that can do nothing and has no sound", bare.keys === "previous,toggle,next" && !bare.off && !bare.volume && !bare.hint && bare.fits, bare); await M.shot("music-bare");
  const quiet = await M.run(`const stopped = wheel($("cover"), 120); await rest(50); return [stopped, sent("music_turn").length, getComputedStyle($("loud")).display, $("trouble").textContent]`); ok("the wheel without a sound does nothing", quiet.join() === "true,0,none,", quiet);
  const half = await M.run(`fire("music-modes", ${JSON.stringify(modes(null, null, null, { shuffle: true, repeat: false }))}); await rest(50); return [seen(), $("shuffle").title]`); ok("only shuffle, and nobody knows whether it is on", half[0].keys === "shuffle,previous,toggle,next" && half[0].shuffle === null && !half[0].off && half[1], half);
  const other = await M.run(`fire("music-modes", { ...${JSON.stringify(modes(true, "one"))}, id: "spotify.exe" }); await rest(50); return seen().keys`); ok("news about another player changes nothing", other === "previous,toggle,next", other);
  const gone = await M.run(`fire("music-modes", null); fire("music-volume", null); await rest(50); return seen().keys`); ok("no answer at all is fine too", gone === "previous,toggle,next", gone);
  for (const [remote, words] of [["waiting", ""], ["strange", /Aeri/]]) { const said = await M.run(`fire("music-modes", ${JSON.stringify(nothing(remote))}); await rest(50); return [seen().hint, $("enough").offsetWidth]`); ok(`Aeri is ${remote}`, (words ? words.test(said[0]) && !said[0].includes("Stream Deck") : said[0] === "") && !said[1], said); if (words) await M.shot("music-strange"); }
  await M.done();
}

// The words about the switch go away for good, and coming back to the window asks again.
if (looks) {
  const M = await open(nothing("off"), loud);
  const asked = await M.run(`const before = sent("music_modes").length; dispatchEvent(new Event("focus")); await rest(50); return sent("music_modes").length - before`); ok("coming back asks Aeri again", asked === 1, asked);
  const away = await M.run(`$("enough").click(); await rest(50); const now = seen(); fire("music-modes", ${JSON.stringify(nothing("off"))}); await rest(50); return [now.hint, seen().hint, now.fits]`); ok("the words about the switch can be sent away", away.join() === ",,true", away);
  await M.go(null, 600); const later = await M.run(`await new Promise((r) => setTimeout(r, 300)); const n = document.getElementById("switch"); const gone = !n.offsetWidth; localStorage.clear(); return gone`); ok("they do not come back", later, later);
  await M.done();
}

// Clicks: what is sent, what is shown at once, quick ones and a refusal.
if (clicks) {
  const M = await open(modes(false, "off"), loud);
  const names = await M.run(`const out = []; for (const [s, r] of [[false, "off"], [true, "all"], [true, "one"]]) { fire("music-modes", { ...${JSON.stringify(modes(false, "off"))}, shuffle: s, repeat: r }); await rest(20); out.push($("shuffle").title, $("repeat").title, $("repeat").ariaLabel); } fire("music-modes", ${JSON.stringify(modes(false, "off"))}); return out`); ok("the hints say what is on and what a click does", names.every(Boolean) && new Set(names).size === 8, names);
  const quick = await M.run(`window.slow = { music_press: 150 }; $("repeat").click(); $("repeat").click(); $("shuffle").click(); await rest(60); const now = [$("repeat").dataset.mode, $("shuffle").ariaPressed]; await rest(120); fire("music-modes", ${JSON.stringify(modes(true, "one"))}); await rest(250); return [now, sent("music_press").map((a) => [a.id, a.press, a.on ?? a.mode].join(" ")), $("repeat").dataset.mode]`);
  ok("quick clicks: the last one counts", quick[0].join() === "one,true" && quick[1].join() === "ytm-rs.exe repeat all,ytm-rs.exe shuffle true,ytm-rs.exe repeat one" && quick[2] === "one", quick);
  const refused = await M.run(`window.slow = {}; window.refuse = { music_press: "Aeri nie odpowiada." }; $("shuffle").click(); await rest(80); return [$("shuffle").ariaPressed, $("trouble").textContent, seen().fits]`); ok("a refusal goes back and says why", refused.join() === "true,Aeri nie odpowiada.,true", refused);
  const mute = await M.run(`window.refuse = {}; $("mute").click(); await rest(40); fire("music-volume", at(40, true)); await rest(40); const now = [$("percent").textContent, $("level").value, $("mute").ariaPressed, $("mute").firstChild.dataset.level]; $("mute").click(); await rest(40); return [...now, ...sent("music_mute").map((a) => a.muted), sent("quick_set").length]`); ok("the speaker mutes only the player", mute.join() === "0%,40,true,mute,true,false,0", mute); await M.shot("music-muted");
  await M.done();
}

// The slider: one order at a time, the newest value next, and late news does not pull it back.
if (clicks) {
  const M = await open(modes(false, "off"), loud);
  const drag = await M.run(`window.slow = { music_level: 120 }; const n = $("level"); n.dispatchEvent(new PointerEvent("pointerdown")); const jumps = [];
    for (const v of [50, 60, 70, 80]) { n.value = v; n.dispatchEvent(new Event("input")); await rest(25); fire("music-volume", at(45, false)); await rest(5); jumps.push(+n.value, $("percent").textContent); }
    await rest(300); const held = +n.value; n.dispatchEvent(new PointerEvent("pointerup")); fire("music-volume", at(80, false)); await rest(600); return { jumps, held, sent: sent("music_level").map((a) => a.level), end: [+n.value, $("percent").textContent] }`);
  ok("dragging with late news", drag.jumps.join() === "50,50%,60,60%,70,70%,80,80%" && drag.held === 80 && drag.sent[0] === 50 && drag.sent.at(-1) === 80 && drag.sent.length < 4 && drag.end.join() === "80,80%", drag);
  const lost = await M.run(`window.slow = {}; window.refuse = { music_level: "Ten odtwarzacz nie otworzył jeszcze dźwięku." }; const n = $("level"); n.value = 10; n.dispatchEvent(new Event("input")); await rest(600); window.refuse = {}; return [+n.value, $("trouble").textContent]`); ok("a refused level goes back", lost[0] === 80 && lost[1], lost);
  await M.done();
}

// The wheel over a white and a black cover.
if (looks) for (const cover of ["white", "black"]) {
  const M = await open(modes(true, "all"), loud, { cover, scheme: cover === "white" ? "light" : "dark" });
  const turned = await M.run(`window.slow = { music_turn: 60 }; const hint = $("cover").title, stopped = []; for (let i = 0; i < 4; i++) stopped.push(wheel($("loud"), 120)); await rest(150); fire("music-volume", at(48, false)); await rest(250);
    const n = $("loud"); return { hint, stopped: stopped.every(Boolean), sent: sent("music_turn").map((a) => a.by), on: +getComputedStyle(n).opacity, text: n.textContent, bar: Math.round(parseFloat(getComputedStyle(n.querySelector("i")).backgroundSize) || 0), title: $("cover").title, moved: scrollY + document.body.scrollTop, slider: +$("level").value }`);
  ok(`the wheel over a ${cover} cover`, turned.hint.split("\n").length === 2 && turned.stopped && turned.sent.join() === "2,6" && turned.on === 1 && turned.text === "48%" && !turned.title && !turned.moved && turned.slider === 48, turned); await M.shot(`music-wheel-${cover}`);
  const late = await M.run(`await rest(500); const still = +getComputedStyle($("loud")).opacity; await rest(900); return [still, +getComputedStyle($("loud")).opacity, Boolean($("cover").title), sent("music_open").length]`); ok("the number goes away by itself", late.join() === "1,0,true,0", late);
  await M.done();
}
// A real mouse on the slider: only the left button holds it, and it can be let go anywhere.
const other = { ...song, id: "Spotify.exe", source: "spotify", title: "Inny utwór", position: 0 };
const mouse = (M, type, [x, y], button = "left") => M.send("Input.dispatchMouseEvent", { type, x, y, button, buttons: type === "mouseReleased" ? 0 : button === "right" ? 2 : 1, clickCount: 1 });
const spot = (M, id, part) => M.run(`const r = $("${id}").getBoundingClientRect(); return [r.left + 6 + (r.width - 12) * ${part}, r.top + r.height / 2]`);
if (clicks) {
  const M = await open(modes(false, "off"), loud); const here = await spot(M, "level", .4), far = [here[0], 100], [value] = [`return +$("level").value`];
  for (const button of ["right", "middle", "left"]) {
    await mouse(M, "mousePressed", here, button); await mouse(M, "mouseMoved", far, button); await mouse(M, "mouseReleased", far, button);
    const level = { right: 20, middle: 30, left: 25 }[button], now = await M.run(`await rest(450); fire("music-volume", at(${level})); await rest(450); ${value}`); ok(`the ${button} button let go elsewhere`, now === level, now);
  }
  for (const [what, end] of [["a window that lost the focus", `dispatchEvent(new Event("blur"))`], ["a closed pop-up", `fire("close")`]]) {
    await mouse(M, "mousePressed", await spot(M, "level", .5)); const now = await M.run(`await rest(500); fire("music-volume", at(70)); await rest(450); const held = +$("level").value; ${end}; await rest(900); return [held, +$("level").value]`); await mouse(M, "mouseReleased", far);
    ok(`${what} lets the slider go`, now[0] !== 70 && now[1] === 70, now); await M.run(`await rest(450); fire("music-volume", at(40)); await rest(450)`);
  }
  await M.done();
}

// Another player starts in the middle: nothing meant for the first one reaches it.
if (clicks) {
  const M = await open(modes(false, "off"), loud); const a = await spot(M, "level", .5), b = await spot(M, "level", .8);
  await M.run(`window.slow = { music_level: 1200, music_turn: 200 }`); await mouse(M, "mousePressed", a); await mouse(M, "mouseMoved", await spot(M, "level", .6));
  await M.run(`fire("music", { player: true, track: ${JSON.stringify(other)} }); fire("music-volume", at(15, false, "Spotify.exe"))`); await mouse(M, "mouseMoved", b);
  const drag = await M.run(`const now = +$("level").value; await rest(1500); return [now, ...sent("music_level").map((a) => a.id)]`); await mouse(M, "mouseReleased", b); const after = await M.run(`await rest(500); return [+$("level").value, sent("music_level").length]`);
  ok("a drag ends with its player", drag.join() === "15,ytm-rs.exe" && after.join() === "15,1", [drag, after]);
  await mouse(M, "mousePressed", a); await mouse(M, "mouseReleased", a); const next = await M.run(`await rest(300); return sent("music_level").at(-1).id`); ok("the next drag is for the new one", next === "Spotify.exe", next);
  const wheel = await M.run(`wheel($("cover"), 120); wheel($("cover"), 120); fire("music-volume", at(40)); await rest(500); wheel($("cover"), 120); await rest(20); return sent("music_turn").map((a) => [a.id, a.by].join(" "))`); ok("so does the wheel", wheel.join() === "Spotify.exe 2,ytm-rs.exe 2", wheel);
  await M.done();
}
if (clicks) for (const back of [false, true]) {
  const M = await open(modes(false, "off"), loud);
  const seen = await M.run(`window.${back ? "refuse = { music_press: 'Nie.' }; window.slow" : "slow"} = { music_press: 200 }; $("repeat").click(); $("repeat").click(); await rest(50); fire("music", { player: true, track: ${JSON.stringify(other)} }); fire("music-modes", { ...${JSON.stringify(modes(false, "off", null))}, id: "Spotify.exe" }); await rest(20); const shown = $("repeat").dataset.mode; await rest(500); return [shown, $("repeat").dataset.mode, $("trouble").textContent, ...sent("music_press").map((a) => [a.id, a.mode].join(" "))]`);
  ok(`quick clicks end with their player${back ? ", also a refused one" : ""}`, seen.join() === "off,off,,ytm-rs.exe all", seen); await M.done();
}

// An answer before its event, and the speaker clicked twice.
if (clicks) {
  const M = await open(modes(false, "off"), loud);
  const early = await M.run(`const shown = []; for (let i = 0; i < 3; i++) { $("repeat").click(); await rest(20); shown.push($("repeat").dataset.mode); } return [...shown, ...sent("music_press").map((a) => a.mode)]`); ok("an answer before its event is enough", early.join() === "all,one,off,all,one,off", early);
  const stays = await M.run(`window.slow = { music_press: 60 }; fire("music-modes", ${JSON.stringify(modes(false, "off"))}); $("shuffle").click(); const now = $("shuffle").ariaPressed; await rest(150); return [now, $("shuffle").ariaPressed]`); ok("shuffle stays on after the answer", stays.join() === "true,true", stays);
  const twice = await M.run(`window.slow = { music_mute: 80 }; const name = $("mute").ariaLabel, seen = []; for (let i = 0; i < 2; i++) { $("mute").click(); seen.push($("mute").ariaPressed); } await rest(300); return [...seen, ...sent("music_mute").map((a) => a.id + a.muted), name === $("mute").ariaLabel]`); ok("the speaker follows what it shows", twice.join() === "true,false,ytm-rs.exetrue,ytm-rs.exefalse,true", twice);
  const raised = await M.run(`window.slow = { music_level: 60 }; await rest(450); fire("music-volume", at(40, true)); await rest(20); const n = $("level"); n.value = 60; n.dispatchEvent(new Event("input")); $("mute").click(); const now = $("mute").ariaPressed; await rest(200); return [now, ...calls.filter(([n]) => /music_(level|mute)/.test(n)).slice(-2).map(([n, a]) => n + (a.level ?? a.muted))]`); ok("raised and muted at once, in this order", raised.join() === "true,music_level60,music_mutetrue", raised);
  const no = await M.run(`await rest(450); fire("music-volume", at(40)); await rest(20); window.refuse = { music_mute: "Nie da się." }; $("mute").click(); const now = $("mute").ariaPressed; await rest(500); return [now, $("mute").ariaPressed, $("trouble").textContent]`); ok("a refused speaker goes back", no.join() === "true,false,Nie da się.", no);
  const kept = await M.run(`window.refuse = { music_turn: "Kółko." }; const texts = []; wheel($("cover"), 120); await rest(30); texts.push($("trouble").textContent); window.refuse = {}; wheel($("cover"), 120); await rest(30); texts.push($("trouble").textContent); window.refuse = { music_press: "Guzik." }; $("next").click(); await rest(30); window.refuse = {}; wheel($("cover"), 120); $("level").dispatchEvent(new Event("input")); await rest(100); texts.push($("trouble").textContent); $("toggle").click(); await rest(30); texts.push($("trouble").textContent); return texts`); ok("the wheel takes away only its own trouble", kept.join() === "Kółko.,,Guzik.,", kept);
  await M.done();
}

if (clicks) {
  const M = await open(modes(false, "off"), loud, { extra: { music_press: false } });
  const deaf = await M.run(`$("shuffle").click(); const now = $("shuffle").ariaPressed; await rest(50); return [now, $("shuffle").ariaPressed]`); ok("a player that showed no change is not believed", deaf.join() === "true,false", deaf); await M.done();
}

// Seeking belongs to the track it started in.
if (clicks) for (const [what, track] of [["another player", other], ["the next track", { ...song, title: "Następny", position: 0 }], ["the same track", { ...song, position: 62000 }]]) {
  const M = await open(modes(false, "off"), loud), a = await spot(M, "seek", .3), b = await spot(M, "seek", .6);
  await mouse(M, "mousePressed", a); await mouse(M, "mouseMoved", b); await M.run(`fire("music", { player: true, track: ${JSON.stringify(track)} }); await rest(50)`); await mouse(M, "mouseMoved", [b[0] + 9, b[1]]); await mouse(M, "mouseReleased", b);
  const seen = await M.run(`await rest(100); const first = $("passed").textContent; await rest(1300); return [sent("music_press").filter((a) => a.press === "seek").length, first !== $("passed").textContent, first]`);
  ok(`seeking and ${what}`, seen[0] === (what === "the same track" ? 1 : 0) && seen[1] && (seen[0] || seen[2] === "0:00"), seen); await M.done();
}
if (clicks) {
  const M = await open(modes(false, "off"), loud), a = await spot(M, "seek", .3), b = await spot(M, "seek", .6);
  await mouse(M, "mousePressed", a); await mouse(M, "mouseMoved", b); await M.run(`fire("music", { player: true, track: null }); await rest(50)`); await mouse(M, "mouseReleased", b);
  const seen = await M.run(`fire("music", { player: true, track: ${JSON.stringify({ ...song, position: 0 })} }); await rest(100); const first = $("passed").textContent; await rest(1300); return [first, $("passed").textContent, sent("music_press").length]`); ok("music that stopped under the hand counts again", seen[0] === "0:00" && seen[1] !== "0:00" && !seen[2], seen);
  const focus = await M.run(`fire("music-modes", ${JSON.stringify(nothing("off"))}); await rest(30); $("enough").focus(); $("enough").click(); const one = document.activeElement.id; localStorage.clear(); return one`); ok("the keyboard stays next to what was sent away", focus === "mute", focus);
  await M.done();
}
console.log(logs.filter((l) => !l.includes("favicon")));
if (bad) process.exitCode = 1;
end();
