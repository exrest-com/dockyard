// Changing the layout in a running program: the bar and the dock leave the screen, wait for the program to move their windows, and come back.
// Saves a strip of pictures of the way out and back, one row per moment.
import fs from "node:fs";
import { look, end, style, sleep } from "./preview.mjs";
let bad = 0;
const ok = (what, right, seen = "") => { if (!right) bad++; console.log(right ? "ok  " : "BAD ", what, right ? "" : JSON.stringify(seen)); };
const apps = (count) => Array.from({ length: count }, (_, i) => ({ name: `Program ${i}`, target: `C:\\app${i}.exe`, also: [] }));
const groups = apps(5).map((app, i) => ({ ...app, windows: [{ id: i, title: app.name }], active: i === 1 }));
const parts = Object.fromEntries(["bar", "shelf", "start", "search", "quick", "calendar", "preview", "weather", "music", "assistant", "meters", "github"].map((name) => [name, true]));
const answers = {
  items: apps(4), groups,
  panel_ready: { groups, shown: true, parts, status: { volume: 60, muted: false, network: "wifi", battery: null, charging: false } },
  weather: { place: { name: "Przykładowo" }, show_place: true, data: { current: { temperature_2m: 3, apparent_temperature: 1, weather_code: 2, is_day: 1 } } },
  github_news: { on: true, ready: true, trouble: null, latest: null, unread: 0, arrived: [] },
  music_state: { starting: false, track: null },
};
const seen = `const { transform, opacity } = getComputedStyle(node); const at = new DOMMatrix(transform);
  return { step: document.documentElement.dataset.shift ?? "", edge: document.documentElement.dataset.edge, docked: document.documentElement.hasAttribute("data-docked"), y: Math.round(at.f), opacity: Number(Number(opacity).toFixed(2)) }`;
const to = (id, shift) => `fire("look", ${JSON.stringify({ style: style(id), docked: id === "macos", shift })});`;

const pages = [["panel.html", "panel-0", "document.body", 1920, 48], ["bar.html", "bar", `document.querySelector("#shelf")`, 1100, 190]];
// One after another: a browser slows down the clocks of a page in the background.
for (const [file, label, node, width, height] of pages) {
  const page = await look(file, answers, label, width, height);
  const now = () => page.run(`const node = ${node}; ${seen}`);
  if (label === "bar") await page.run(`fire("dock", { mode: "open", over: false }); await new Promise((r) => setTimeout(r, 350));`);
  const rest = await now();

  for (const [id, before, after, n] of [["macos", "bottom", "top", 1], ["dockyard", "top", "bottom", 2]]) {
    await page.run(to(id, n));
    const first = await now();
    ok(`${label} to ${id}: leaves in its old shape`, first.step === "out" && first.edge === before, first);
    await page.run(`for (let i = 0; i < 60 && document.documentElement.dataset.shift !== "wait"; i++) await new Promise((r) => setTimeout(r, 25)); await new Promise((r) => setTimeout(r, 60))`);
    const gone = await now();
    const beyond = label === "bar" ? gone.y > 40 : id === "macos" ? gone.y <= -40 : gone.y >= 30;
    ok(`${label} to ${id}: waits out of sight behind the new edge`, gone.step === "wait" && gone.edge === after && gone.opacity === 0 && beyond, gone);
    // A computed style does not show glass that the browser painted outside of the body, so compare pictures too.
    const picture = async (name) => { await page.shot(name); return fs.readFileSync(`.preview/${name}.png`, "base64"); };
    const waiting = await picture(`shift-${label}-${id}-waiting`);
    await page.run(`document.body.style.display = "none"`);
    const empty = await picture(`shift-${label}-${id}-empty`);
    await page.run(`document.body.style.display = ""`);
    ok(`${label} to ${id}: nothing is left on the screen while it waits`, waiting === empty);
    await page.run(`fire("landed", ${n})`);
    for (let i = 0; i < 6; i++) { await sleep(35); await page.shot(`shift-${label}-${id}-${i}`); }
    await sleep(1300);
    const back = await now();
    ok(`${label} to ${id}: comes back and rests`, back.step === "" && back.opacity === 1 && back.y === rest.y && (await page.run(`return document.getAnimations().filter((a) => a.animationName === "arrive").length`)) === 0, back);
  }

  // A second click before the first change has finished, and a slider in the middle of it: the last word wins and the bar always comes back.
  await page.run(`${to("macos", 3)} await new Promise((r) => setTimeout(r, 60)); ${to("dockyard", 4)} await new Promise((r) => setTimeout(r, 200)); fire("landed", 3);`);
  const early = await now();
  ok(`${label}: the first landing does not count for the second change`, early.step === "wait" && early.edge === "bottom", early);
  await page.run(`${to("macos", 0)} fire("landed", 4); await new Promise((r) => setTimeout(r, 1300))`);
  const last = await now();
  ok(`${label}: a change on the way is not lost`, last.step === "" && last.edge === "top" && last.opacity === 1, last);

  // A second click in the last moment, when the first landing is already known.
  await page.run(`${to("dockyard", 5)} fire("landed", 5); for (let i = 0; i < 200 && document.documentElement.dataset.shift !== "wait"; i++) await new Promise((r) => setTimeout(r, 1)); ${to("macos", 6)} await new Promise((r) => setTimeout(r, 200))`);
  const late = await now();
  ok(`${label}: a click in the last moment waits for its own landing`, late.step === "wait" && late.edge === "top", late);
  await page.run(`fire("landed", 6); await new Promise((r) => setTimeout(r, 1300))`);

  // The program never answers.
  await page.run(`${to("dockyard", 7)} await new Promise((r) => setTimeout(r, 2400))`);
  const alone = await now();
  ok(`${label}: comes back even without an answer`, alone.step === "" && alone.opacity === 1 && alone.edge === "bottom", alone);

  // Something in the page breaks on the way.
  await page.run(`const fail = () => { throw new Error("made up by the test"); };
    ${to("macos", 8)} await new Promise((r) => setTimeout(r, 60)); Element.prototype.getBoundingClientRect = ((old) => function () { return document.documentElement.dataset.shift === "wait" ? fail() : old.call(this); })(Element.prototype.getBoundingClientRect);
    CSSStyleDeclaration.prototype.setProperty = ((old) => function (...all) { return document.documentElement.dataset.shift === "wait" ? fail() : old.apply(this, all); })(CSSStyleDeclaration.prototype.setProperty);
    fire("landed", 8); await new Promise((r) => setTimeout(r, 1500))`);
  const broken = await now();
  ok(`${label}: comes back even after a mistake in the page`, broken.step === "" && broken.opacity === 1, broken);

  // An ordinary change happens at once.
  await page.run(to("macos", 0));
  const plain = await now();
  ok(`${label}: other changes stay in place`, plain.step === "" && plain.edge === "top", plain);
  console.log("errors", label, page.log.filter((line) => !line.includes("favicon") && !line.includes("made up by the test")));
}

// The dock goes from edge to edge: out through the one it stood at, and in through the new one.
{
  const [width, height] = [1100, 700];
  const at = (side, shift) => `fire("look", ${JSON.stringify({ style: { ...style("macos"), dock: { ...style("macos").dock, side } }, docked: true, shift })});`;
  const page = await look("bar.html", { ...answers, look: { style: style("macos"), docked: true } }, "bar", width, height);
  await page.run(`fire("dock", { mode: "open", over: false }); await new Promise((r) => setTimeout(r, 350));`);
  const now = () => page.run(`const node = document.querySelector("#shelf"), { opacity } = getComputedStyle(node), b = node.getBoundingClientRect(), { dataset } = document.documentElement;
    return { step: dataset.shift ?? "", side: dataset.side ?? "bottom", opacity: Number(Number(opacity).toFixed(2)), left: Math.round(b.left), right: Math.round(innerWidth - b.right), bottom: Math.round(innerHeight - b.bottom), tall: b.height > b.width }`);
  const start = await now();
  ok("dock: starts at the bottom", start.bottom === 8 && !start.tall, start);
  let n = 0;
  for (const [from, to] of [["bottom", "left"], ["left", "right"], ["right", "bottom"]]) {
    n++;
    // Frame by frame, because the way out is short: the lowest distance from the old edge while the page still has its old shape.
    const out = await page.run(`${at(to, n)} const node = document.querySelector("#shelf"), far = { left: (b) => b.left, right: (b) => innerWidth - b.right, bottom: (b) => innerHeight - b.bottom }[${JSON.stringify(from)}]; let least = 9e9, sides = new Set();
      for (let i = 0; i < 80 && document.documentElement.dataset.shift !== "wait"; i++) { least = Math.min(least, far(node.getBoundingClientRect())); sides.add(document.documentElement.dataset.side ?? "bottom"); await new Promise(requestAnimationFrame); } return { least, sides: [...sides] }`);
    ok(`dock ${from} to ${to}: leaves through the old edge`, out.least < 0 && out.sides.length === 1 && out.sides[0] === from, out);
    await sleep(80);
    const gone = await now();
    ok(`dock ${from} to ${to}: waits behind the new edge`, gone.step === "wait" && gone.side === to && gone.opacity === 0 && gone[to] < -60 && gone.tall === (to !== "bottom"), gone);
    await page.run(`fire("landed", ${n})`);
    await sleep(170); await page.shot(`shift-dock-${to}`); await sleep(1250);
    const back = await now();
    ok(`dock ${from} to ${to}: comes back and rests`, back.step === "" && back.opacity === 1 && back[to] === 8, back);
    const size = await page.run(`return calls.filter(([name]) => name === "set_layout").at(-1)[1]`);
    ok(`dock ${from} to ${to}: the program knows the new size`, size.height > size.width === (to !== "bottom") && Math.min(size.width, size.height) === 70, size);
  }
  const end = await now();
  ok("dock: at the bottom it is where it was", JSON.stringify(end) === JSON.stringify(start), end);
  console.log("errors dock", page.log.filter((line) => !line.includes("favicon")));
}
if (bad) process.exitCode = 1;
end();
