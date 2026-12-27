// The control centre (ui/quick.*) in both looks: tiles, their pages, switches, sliders, music, and the height of the window.
// `node tools/preview/quick.mjs mac` looks at one of them only, so that both can run at once on different ports.
import { look, end, style, sleep } from "./preview.mjs"; import { all } from "./computer.mjs";
let bad = 0;
const ok = (name, good, extra = "") => { if (!good) bad++; console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(extra)); };
const cover = "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><rect width="80" height="80" fill="#5b3fa8"/><circle cx="52" cy="30" r="20" fill="#f4a259"/></svg>');
const mark = (c) => "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="${c}"/></svg>`);
const app = (id, name, level, muted = false) => ({ id, name, target: id, level, muted });
const sound = { output: { level: 62, muted: false }, input: { level: 80, muted: false }, outputs: [{ id: "a", name: "Głośniki", adapter: "Realtek", current: true }, { id: "b", name: "Słuchawki bezprzewodowe", adapter: "USB Audio", current: false }], inputs: [{ id: "m", name: "Mikrofon", adapter: "USB Audio", current: true }], apps: [app("x", "Discord", 70), app("y", "Przeglądarka", 100), app("z", "Dźwięki systemowe", 40, true)] };
const net = (name, signal, connected, known, secured = true) => ({ name, signal, secured, connected, known });
const network = { kind: "wifi", name: "Dom", access: "internet", vpn: null, wifi: { on: true, blocked: false, networks: [net("Dom", 90, true, true), net("Biuro", 60, false, true), net("Sąsiad", 25, false, false)] } };
const wired = { kind: "wired", name: "Sieć 2", access: "internet", vpn: null, wifi: { on: false, blocked: false, networks: [] } };
const bluetooth = { on: true, devices: [{ name: "Słuchawki", connected: true }, { name: "Myszka", connected: false }] };
const screens = [{ id: "1", name: "Monitor główny", level: 70 }];
const track = { id: "t", title: "Nocny kurs przez całe miasto", artist: "Zespół", album: "", cover: "c", playing: true, position: 60_000, duration: 200_000, rate: 1, can: { play: true, pause: true, next: true, previous: true, seek: true } };
const music = { track, player: true, starting: false, others: true, place: "own", places: [] };
const full = { sound, network, bluetooth, screens, battery: null };
const LOOKS = { tiles: { style: style("dockyard"), docked: false, explorer: "tiles" }, mac: { style: style("macos"), docked: true, explorer: "columns" } };
async function open(kind, state = full, { scheme = "dark", height = 780, more = {} } = {}) {
  const page = await look("quick.html", { current_popup: "quick", quick_state: state, popup_corner: [1000, 0], center_state: { ...all, music: true }, music_state: music, music_cover: cover, icon: mark("#5865f2"), look: LOOKS[kind], ...more }, "quick", 376, height, scheme);
  await page.run(`window.$ = (q) => document.querySelector(q); window.$$ = (q) => [...document.querySelectorAll(q)]; window.box = (n) => (typeof n === "string" ? $(n) : n).getBoundingClientRect(); window.sent = (name) => calls.filter(([n]) => n === name).map(([, a]) => a); window.wait = (ms) => new Promise((r) => setTimeout(r, ms)); window.seen = (n) => (typeof n === "string" ? $(n) : n).checkVisibility({ visibilityProperty: true })`);
  return page;
}
/** Nothing sticks out of the card, and no two controls lie on each other. */
const tidy = `const card = box("body"); const parts = $$(".tile, .card, .item, .app, .strip, footer, header, h2, .to, .key").filter((n) => seen(n) && box(n).width);
  const out = parts.filter((n) => { const r = box(n); return r.left < card.left - 1 || r.right > card.right + 1 || (!n.closest(".scroll, main") && (r.top < card.top - 1 || r.bottom > card.bottom + 1)); }).map((n) => n.id || n.className);
  const tiles = $$(".tile, .card").filter(seen).map((n) => [n.id, box(n)]); const over = []; for (const [i, a] of tiles.entries()) for (const b of tiles.slice(i + 1)) if (a[1].left < b[1].right - 1 && b[1].left < a[1].right - 1 && a[1].top < b[1].bottom - 1 && b[1].top < a[1].bottom - 1) over.push(a[0] + "/" + b[0]);
  return [...out, ...over, ...(card.bottom > innerHeight ? ["too tall"] : [])];`;
const logs = [];
const done = (page) => logs.push(...page.log.filter((l) => !l.includes("favicon")));

async function walk(kind) {
  const P = await open(kind);
  const check = (name, good, extra) => ok(`${kind}: ${name}`, good, extra);
  await sleep(300); await P.shot(`quick-${kind}`);
  check("everything fits", !(await P.run(tidy)).length, await P.run(tidy));
  check("the window is cut to the card", await P.run(`return sent("quick_fit").at(-1).height === document.body.offsetHeight`), await P.run(`return [sent("quick_fit").at(-1), document.body.offsetHeight]`));
  check("tiles say what is on", await P.run(`return $("#wifi small").textContent === "Dom" && $("#wifi .knob").ariaChecked === "true" && $("#bluetooth small").textContent === "Słuchawki" && $("#talk small").textContent === "USB Audio" && !seen("#network")`));
  // Switches: at once, back after a failure, and only one order at a time.
  const turned = await P.run(`slow = { quick_set: 150 }; $("#wifi .knob").click(); $("#wifi .knob").click(); const now = $("#wifi .knob").ariaChecked; await wait(250); return { now, sent: sent("quick_set").map((a) => a.change) }`);
  check("the round button turns Wi-Fi off, once", turned.now === "false" && JSON.stringify(turned.sent) === '[{"what":"wifi","on":false}]', turned);
  const failed = await P.run(`fire("network", ${JSON.stringify(network)}); const old = window.__TAURI__.core.invoke; window.broken = old; const real = $("#wifi .knob"); return real.ariaChecked`);
  check("the real state wins", failed === "true", failed);
  const mic = await P.run(`$("#talk .knob").click(); await wait(200); return sent("quick_set").at(-1).change`);
  check("the microphone tile mutes", mic.what === "mute" && mic.input && mic.muted, mic);
  // Sliders.
  const slid = await P.run(`await wait(450); const r = $("#volume input"); r.value = 20; r.dispatchEvent(new Event("input")); await wait(250); return { sent: sent("quick_set").at(-1).change, at: $("#volume .strip").style.getPropertyValue("--at") }`);
  check("the volume slider sends its level", slid.sent.what === "level" && slid.sent.level === 20 && slid.at === "0.2", slid);
  const ends = await P.run(`const s = $("#volume .strip"), r = $("#volume input"), l = $("#volume .lead"); return { lead: box(l).right <= box(r).left + 3, tall: box(r).height >= 22, bar: box(s).height }`);
  check("the handle never hides under the icon", ends.lead && ends.tall, ends);
  const spun = await P.run(`const r = $("#levels .strip"); r.dispatchEvent(new WheelEvent("wheel", { deltaY: -100, wheelDeltaY: 120, bubbles: true, cancelable: true })); await wait(200); return sent("quick_set").at(-1).change`);
  check("the wheel works over brightness", spun.what === "brightness" && spun.id === "1", spun);
  await P.run(`fire("sound", ${JSON.stringify({ ...sound, output: { level: 62, muted: true }, input: { level: 80, muted: true } })}); await wait(700)`); await P.shot(`quick-${kind}-muted`);
  check("muted sound and microphone show it", await P.run(`return $("#volume .strip").classList.contains("muted") && $("#volume .lead").ariaPressed === "true" && $("#talk small").textContent === "Wyciszony" && !$("#talk").classList.contains("on")`));
  check("the name of the speaker does not change with its state", await P.run(`return $("#volume .lead").ariaLabel === "Wycisz dźwięk" && $("#volume .lead").title === "Włącz dźwięk"`));
  await P.run(`fire("sound", ${JSON.stringify(sound)}); await wait(100)`);
  // A right press that ends somewhere else is not a hand on the slider.
  const [x, y] = await P.run(`await wait(450); const r = box($("#volume input")); return [r.left + r.width / 2, r.top + r.height / 2]`);
  for (const [type, down, buttons] of [["mousePressed", 0, 2], ["mouseMoved", 150, 2], ["mouseReleased", 150, 0]]) await P.send("Input.dispatchMouseEvent", { type, x, y: y + down, button: "right", buttons, clickCount: 1 });
  const freed = await P.run(`fire("sound", ${JSON.stringify({ ...sound, output: { level: 21, muted: false } })}); await wait(900); const at = +$("#volume input").value; fire("sound", ${JSON.stringify(sound)}); await wait(100); return at`);
  check("a right press let go elsewhere does not hold the slider", freed === 21, freed);
  // Pages.
  for (const [tile, page] of [["#wifi .open", "wifi"], ["#bluetooth .open", "bluetooth"], ["#talk .open", "talk"], ["#mixer", "mixer"], [kind === "mac" ? ".round" : ".to", "sound"]]) {
    await P.run(`$("${tile}").click(); await wait(560)`); await P.shot(`quick-${kind}-${page}`);
    const state = await P.run(`return { shown: seen("#${page}-page"), front: seen("#front"), key: document.activeElement.className, fit: sent("quick_fit").at(-1).height === document.body.offsetHeight }`);
    check(`${page} opens its page`, state.shown && !state.front && state.key === "back" && state.fit, state);
    check(`${page} fits`, !(await P.run(tidy)).length, await P.run(tidy));
    if (page === "wifi") {
      // A click connects at once, so the list may not move under the pointer.
      const order = await P.run(`const names = () => $$("#networks b").map((n) => n.textContent).join(); fire("network", ${JSON.stringify({ ...network, wifi: { ...network.wifi, networks: [net("Nowa", 99, false, false), net("Biuro", 95, false, true), net("Dom", 90, true, true)] } })}); return names()`);
      check("an open list keeps its order", order === "Dom,Biuro,Sąsiad,Nowa", order);
      const joined = await P.run(`$$("#networks .item")[1].click(); await wait(250); $$("#networks .item")[3].click(); return [sent("quick_set").at(-1).change, sent("open_from_popup").at(-1)]`);
      check("a known network joins, a new one opens the settings", joined[0].what === "join" && joined[0].name === "Biuro" && joined[1].target === "ms-settings:network-wifi", joined);
      const off = await P.run(`$("#wifi-page input").click(); await wait(200); fire("network", ${JSON.stringify({ ...network, kind: "none", wifi: { on: false, blocked: false, networks: [] } })}); return [sent("quick_set").at(-1).change, $("#no-networks").textContent, $$("#networks .item").length]`);
      check("the switch on the page works too", off[0].on === false && off[1] === "Wi-Fi jest wyłączone." && off[2] === 0, off);
      const asks = await P.run(`fire("network", ${JSON.stringify({ ...network, wifi: { on: true, blocked: true, networks: [] } })}); $("#no-networks button").click(); return sent("open_from_popup").at(-1).target`);
      check("a hidden list leads to the location settings", asks === "ms-settings:privacy-location", asks);
      await P.run(`fire("network", ${JSON.stringify(network)})`);
    }
    if (page === "sound") { const other = await P.run(`$$("#outputs .item")[0].click(); $$("#outputs .item")[1].click(); await wait(200); return sent("quick_set").at(-1).change`); check("another speaker can be chosen", other.what === "device" && other.id === "b", other); }
    if (page === "mixer") { const one = await P.run(`$("#apps .glyph").click(); await wait(200); return sent("quick_set").at(-1).change`); check("a program can be muted on its own", one.what === "appMute" && one.id === "x" && one.muted, one); }
    check(`${page} has its settings`, await P.run(`$("#${page}-page .link").click(); return sent("open_from_popup").at(-1).target.startsWith("ms-settings:")`));
    await P.run(`$("#${page}-page .back").click(); await wait(560)`);
    check(`${page} goes back`, await P.run(`return seen("#front") && !seen("#${page}-page") && sent("quick_fit").at(-1).height === document.body.offsetHeight`));
  }
  // Music.
  const tune = await P.run(`$("#toggle").click(); await wait(30); const now = $("#now").classList.contains("playing"); $("#next").click(); $("#track").click(); await wait(30); return { now, pressed: sent("music_press").map((a) => a.press), opened: sent("music_open").length, cover: Boolean($("#cover img")) }`);
  check("music: pause, next, cover, and a click opens the player", !tune.now && tune.pressed.join() === "pause,next" && tune.opened === 1 && tune.cover, tune);
  const quiet = await P.run(`fire("music", ${JSON.stringify({ ...music, track: null })}); await wait(50); const said = $("#track b").textContent; $("#toggle").click(); await wait(30); fire("parts", ${JSON.stringify({ ...all, music: false })}); return { said, play: sent("music_play").length, gone: !seen("#now") }`);
  check("without a tune: play starts one, and a switched off widget hides the tile", quiet.said === "Nic nie gra" && quiet.play === 1 && quiet.gone, quiet);
  check("more leads to Windows, Escape closes", await P.run(`$("#windows").click(); dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })); return sent("system")[0].action === "quick" && sent("close_popup").length === 1`));
  const again = await P.run(`$("#wifi .open").click(); await wait(320); fire("close"); fire("open", "quick"); await wait(100); return seen("#front") && !seen("#wifi-page")`);
  check("it always opens on the tiles", again);
  done(P);
}

/** Orders and news that cross on the way, and devices that disappear while their page is open. */
async function crossed(kind) {
  const check = (name, good, extra) => ok(`${kind}: ${name}`, good, extra);
  const P = await open(kind);
  const dark = { ...network, kind: "none", name: null, wifi: { on: false, blocked: false, networks: [] } };
  const twice = await P.run(`$("#wifi .open").click(); await wait(320); slow = { quick_set: 200 }; const s = $("#wifi-page input"); s.click(); s.click(); const during = s.checked; fire("network", ${JSON.stringify(dark)}); await wait(300); return { during, after: s.checked, knob: $("#wifi .knob").ariaChecked, sent: sent("quick_set").map((a) => a.change.on) }`);
  check("a second click on a busy switch changes nothing", !twice.during && !twice.after && twice.knob === "false" && twice.sent.join() === "false", twice);
  const other = await P.run(`const s = $("#wifi-page input"); s.click(); fire("network", ${JSON.stringify(dark)}); await wait(300); return { on: s.checked, knob: $("#wifi .knob").ariaChecked }`);
  check("news that came during an order wins afterwards", !other.on && other.knob === "false", other);
  await P.run(`slow = {}; $("#wifi-page .back").click(); await wait(320)`);
  if (kind === "tiles") {
    const wide = await P.run(`const w = () => box("#windows").width; fire("network", ${JSON.stringify(network)}); const before = w(); $(".to").click(); fire("sound", ${JSON.stringify(sound)}); await wait(50); $("#sound-page .back").click(); await wait(350); return [before, w()]`);
    check("no hole is left in the tiles after a page", wide[0] === wide[1], wide);
  }
  const told = await P.run(`fire("network", ${JSON.stringify(network)}); $("#wifi .open").click(); await wait(320); refuse = { quick_set: "Nie udało się połączyć" }; slow = { quick_set: 150 }; $$("#networks .item")[1].click(); $("#wifi-page .back").click(); await wait(400); refuse = {}; slow = {}; const seenNow = $("#front .trouble").textContent; const r = $("#volume input"); r.value = 33; r.dispatchEvent(new Event("input")); await wait(80); const kept = $("#front .trouble").textContent; return [seenNow, kept]`);
  check("moving a slider does not wipe trouble with something else", told[0] === "Nie udało się połączyć" && told[1] === told[0], told);
  const mute = await P.run(`fire("sound", ${JSON.stringify({ ...sound, output: null })}); await wait(50); const s = [seen("#sound"), seen("#volume")]; $(".to").click(); await wait(320); s.push($$("#outputs .item").length, seen("#volume-too")); $("#sound-page .back").click(); await wait(320); return s`);
  check("without working speakers others can still be chosen", mute.join() === "true,false,2,false", mute);
  const gone = await P.run(`fire("sound", ${JSON.stringify(sound)}); $("#talk .open").click(); await wait(320); fire("sound", ${JSON.stringify({ ...sound, input: null, inputs: [] })}); await wait(50); const mic = [seen("#front"), seen("#talk")]; $("#bluetooth .open").click(); await wait(320); fire("bluetooth", null); await wait(50); return [...mic, seen("#front"), seen("#bluetooth")]`);
  check("the page of an unplugged device closes", gone.join() === "true,false,true,false", gone);
  done(P);
}

/** Rarer computers: a cable, two monitors, a battery, no microphone, and nothing at all. */
async function rare(kind) {
  const check = (name, good, extra) => ok(`${kind}: ${name}`, good, extra);
  const vpn = { ...network, access: "none", vpn: "Praca" };
  const cases = {
    wired: [{ ...full, network: wired, screens: [...screens, { id: "2", name: "Drugi monitor", level: 35 }], sound: { ...sound, output: { level: 0, muted: false } } }, "dark"],
    bare: [{ sound: { ...sound, input: null, inputs: [], apps: [] }, network: { ...wired, wifi: null }, bluetooth: null, screens: [], battery: { level: 64, charging: false, minutes: 150 } }, "dark"],
    light: [{ ...full, network: vpn, sound: { ...sound, output: { level: 100, muted: false } }, battery: { level: 80, charging: true, minutes: null } }, "light"],
    empty: [{ sound: null, network: null, bluetooth: null, screens: null, battery: null }, "dark"],
  };
  for (const [name, [state, scheme]] of Object.entries(cases)) {
    const P = await open(kind, state, { scheme }); await sleep(350); await P.shot(`quick-${kind}-${name}`);
    check(`${name} fits`, !(await P.run(tidy)).length, await P.run(tidy)); done(P);
    if (name === "bare") check("the battery is told", await P.run(`return $("#battery").textContent === "Bateria 64% · 2 godz. 30 min" && seen("#battery")`), await P.run(`return $("#battery").textContent`));
    if (name === "light") { await P.run(`$("#wifi .open").click(); await wait(400)`); await P.shot(`quick-${kind}-light-wifi`); check("trouble with the network is told in full on its page", await P.run(`return $(".about").textContent === "Dom, Brak internetu, VPN: Praca"`)); }
  }
  // A low screen: the card scrolls instead of leaving the window.
  const many = { ...full, network: { ...network, wifi: { ...network.wifi, networks: Array.from({ length: 24 }, (_, i) => net(`Sieć ${i}`, 50, false, true)) } } };
  const L = await open(kind, many, { height: 420 }); await L.run(`$("#wifi .open").click(); await wait(400)`); await L.shot(`quick-${kind}-low`);
  check("a long list scrolls in a low window", await L.run(`return box("body").bottom <= innerHeight && $("#wifi-page .scroll").scrollHeight > $("#wifi-page .scroll").clientHeight && seen("#wifi-page footer") && box("#wifi-page footer").bottom <= box("body").bottom + 1`)); done(L);
}

// One page at a time: a page in the background has its timers slowed down.
const [only] = process.argv.slice(2);
for (const kind of only ? [only] : ["tiles", "mac"]) { await walk(kind); await crossed(kind); await rare(kind); }
console.log(logs);
if (bad || logs.length) process.exitCode = 1;
end();
