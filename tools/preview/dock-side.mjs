// The dock at the left and at the right edge of the screen: a column that grows into the screen (ui/bar.html), and the previews of windows beside it (ui/preview.html).
// Clicks and drags are real mouse events sent to the page. Run it from the project folder with PREVIEW_PORT=9831.
import { BIN, away, calls, center, check, finish, ga, groups, last, logs, look, middle, mouse, open, pins, rects, same, style, wait } from "./dock-rig.mjs";

const sideLook = (side, more = {}) => ({ style: { ...style("macos"), dock: { ...style("macos").dock, side, ...more } }, docked: true, explorer: "columns" });
const WIDE = 416, TALL = 960; // the window that src/dock.rs makes for this dock
async function sideDock(side, { items = [pins[0], pins[1], ga, pins[2], pins[3]], running = groups, scheme = "dark", more, trash = { shown: true, full: true } } = {}) {
  const P = await look("bar.html", { items, groups: running, look: sideLook(side, more), trash_state: trash, trash_take: { made: [], undo: null, stopped: false, skipped: false }, add_paths: [] }, "bar", WIDE, TALL, scheme);
  await P.send("Emulation.setDeviceMetricsOverride", { width: WIDE, height: TALL, deviceScaleFactor: 1, mobile: false, screenWidth: 1920, screenHeight: 1080 });
  await P.run(`fire("items", ${JSON.stringify(items)}); ${open}; window.said = () => { const l = document.getElementById("label"); return l.classList.contains("shown") ? l.textContent : ""; };
    window.files = (kind, x, y, paths = ["C:\\\\a.txt"]) => fire("files-" + kind, { paths, x, y });
    window.column = () => [...document.querySelector("#items").children].filter((n) => n.offsetHeight).map((n) => n.dataset.target ?? (n.className === "slot open" ? "slot" : n.className.split(" ")[0]));`);
  logs.push(P.log);
  return P;
}
const box = async (P, selector) => (await rects(P, selector))[0];

for (const side of ["left", "right"]) {
  const P = await sideDock(side);
  const inward = side === "left" ? 1 : -1; // the way from the edge into the screen
  /** How far something is from the edge of the screen: where it begins and where it ends. */
  const depth = (r) => (side === "left" ? [r.x, r.r] : [WIDE - r.r, WIDE - r.x]);
  const at = (deep) => (side === "left" ? deep : WIDE - deep);

  const rest = await rects(P, ".app"), glass = await box(P, "#shelf");
  check((await P.run(`return document.documentElement.dataset.side`)) === side && rest.every((r, i) => r.x === rest[0].x && r.w === 58 && r.h === 58 && (!i || r.y >= rest[i - 1].b + 2)), `${side}: the icons stand in a column`, JSON.stringify(rest.map((r) => r.y)));
  check(depth(glass)[0] === 8 && glass.w === 70 && Math.abs(glass.y + glass.h / 2 - TALL / 2) < 1, `${side}: the dock stands at the edge, in the middle of its height`, JSON.stringify(glass));
  check(same(await last(P, "set_layout"), { width: glass.w, height: glass.h }), `${side}: the program hears how large the column is`, JSON.stringify(await last(P, "set_layout")));
  check(same(await P.run(`return column()`), ["C:\\browser.exe", "C:\\term.exe", ga.target, "C:\\calc.exe", "C:\\mail.exe", "line", "D:\\Game.exe", "D:\\Music.exe", "line", BIN]), `${side}: the bin is last, at the bottom, after its line`, JSON.stringify(await P.run(`return column()`)));
  const lines = (await rects(P, "#items .line")).filter((r) => r.w);
  check(lines.length === 3 && lines.every((r) => r.w === 28 && r.h === 1 && Math.abs(r.x + 14 - glass.x - 35) < 1), `${side}: lines lie across the dock`, JSON.stringify(lines.map((r) => [r.w, r.h])));
  const dots = (await rects(P, ".dot")).filter((r) => r.w).map((r) => ({ far: depth(r)[0] - depth(rest[0])[0], w: r.w, h: r.h }));
  check(dots.length === 4 && dots.every((d) => d.far === 1 && d.w === 4) && dots[0].h === 12 && dots[1].h === 4, `${side}: dots stand at the edge of the screen`, JSON.stringify(dots));
  await P.shot(`dock-${side}-states-dark`);
  // Before our bar is up, a hidden dock leaves its handle at the same edge.
  await P.run(`fire("dock", { mode: "handle", over: false })`); await wait(300);
  const handle = await box(P, "#handle");
  check(depth(handle)[0] === 3 && handle.w === 4 && handle.h === 72 && Math.abs(handle.y + 36 - TALL / 2) < 1, `${side}: the handle stands at the edge`, JSON.stringify(handle));
  await P.run(open); await wait(400);

  // Magnification: into the screen, with room at both ends, and the label beside the icon.
  for (const [index, name] of [[0, "top"], [3, "middle"], [6, "bottom"]]) {
    await mouse(P, "mouseMoved", ...(await center(P, ".app", index)));
    await wait(450);
    const cells = await rects(P, ".app"), label = await box(P, "#label"), all = await P.run(`return [...document.querySelector("#items").children].filter((n) => n.offsetHeight).map((n) => { const r = n.getBoundingClientRect(); return [r.top, r.bottom]; })`);
    check(cells[index].w > 58 * 1.3 && cells.every((c, i) => i === index || c.w < cells[index].w) && Math.abs(depth(cells[index])[0] - depth(rest[index])[0]) < 0.6, `${side}, ${name}: the icon under the pointer grows into the screen`, JSON.stringify(depth(cells[index]).map(Math.round)));
    check(all.slice(1).every((c, i) => c[0] >= all[i][1] - 0.6) && cells[0].y >= 0 && cells.at(-1).b <= TALL, `${side}, ${name}: nothing overlaps or leaves the window`);
    const tip = await P.run(`return said()`);
    check(tip && depth(label)[0] >= depth(cells[index])[1] + 5 && depth(label)[1] <= WIDE && Math.abs(label.y + label.h / 2 - cells[index].y - cells[index].h / 2) < 1.5, `${side}, ${name}: its label stands beside it`, JSON.stringify([tip, ...depth(label).map(Math.round)]));
    if (index === 3) await P.shot(`dock-${side}-zoom-dark`);
  }
  await away(P);
  const back = await rects(P, ".app");
  check(back.every((c, i) => Math.abs(c.y - rest[i].y) < 0.6 && Math.abs(c.w - 58) < 0.6), `${side}: pointer away, icons back to rest`);

  // Reordering along the dock, and taking an icon off away from the edge.
  const x = glass.x + glass.w / 2, y = async (target) => (await middle(P, target))[1];
  const drag = async (target, points, release = true) => {
    const from = await middle(P, target);
    await mouse(P, "mouseMoved", ...from);
    await mouse(P, "mousePressed", ...from, "left", 1);
    let now = from;
    for (const to of points) { for (let i = 1; i <= 12; i++) await mouse(P, "mouseMoved", now[0] + ((to[0] - now[0]) * i) / 12, now[1] + ((to[1] - now[1]) * i) / 12, "none", 1); now = to; }
    await wait(230);
    if (release) { await mouse(P, "mouseReleased", ...now, "left", 0); await wait(300); }
    return now;
  };
  await drag(pins[0].target, [[x, (await y(pins[2].target)) + 4]]);
  check(same((await last(P, "reorder"))?.targets, [pins[1].target, ga.target, pins[2].target, pins[0].target, pins[3].target]), `${side}: an icon is moved down the dock`, JSON.stringify((await last(P, "reorder"))?.targets));
  await drag(ga.target, [[x, (await y(pins[1].target)) - 6]]);
  check(same((await last(P, "reorder"))?.targets, [ga.target, pins[1].target, pins[2].target, pins[0].target, pins[3].target]), `${side}: a separator is moved up the dock`, JSON.stringify((await last(P, "reorder"))?.targets));
  await drag(groups[2].target, [[x, await y(pins[3].target)]]);
  check((await last(P, "toggle_app"))?.item.target === groups[2].target && (await last(P, "reorder"))?.targets.includes(groups[2].target), `${side}: a running program pulled up among the pinned ones is pinned`);
  await away(P);
  const calm = (await calls(P, "toggle_app")).length;
  const off = await drag(pins[1].target, [[x + inward * 120, await y(pins[1].target)]], false);
  check((await P.run(`return said()`)) === "Puść, żeby zdjąć z półki", `${side}: an icon pulled into the screen says what will happen`, await P.run(`return said()`));
  await P.shot(`dock-${side}-pulled-dark`);
  await mouse(P, "mouseReleased", ...off, "left", 0); await wait(350);
  check((await calls(P, "toggle_app")).length === calm + 1 && (await last(P, "toggle_app")).item.target === pins[1].target, `${side}: and is taken off the dock`);
  await P.run(`fire("items", ${JSON.stringify(pins.filter((pin) => pin !== pins[1]))})`); await wait(250);
  await P.run(`fire("items", ${JSON.stringify(pins)})`); await wait(900); await away(P);

  // Files from the desktop: a space between the icons, then the bin.
  const [first, second, binAt] = [await y(pins[0].target), await y(pins[1].target), await y(BIN)];
  await P.run(`files("enter", ${x}, ${(first + second) / 2})`); await wait(350);
  const made = await P.run(`return column()`), hole = await box(P, ".slot");
  check(made[1] === "slot" && hole.h > 60 && hole.w <= 62, `${side}: a file gets its space in the column`, JSON.stringify([made.slice(0, 3), Math.round(hole.w), Math.round(hole.h)]));
  await P.shot(`dock-${side}-file-dark`);
  await P.run(`files("over", ${x}, ${binAt})`); await wait(300);
  await P.run(`files("over", ${x}, ${await y(BIN)})`); await wait(300);
  check((await P.run(`return said()`)) === "Przenieś do Kosza" && !(await P.run(`return column()`)).includes("slot"), `${side}: over the bin the space closes`, await P.run(`return said()`));
  const eaten = async (deep) => { const before = (await calls(P, "trash_take")).length; const down = await y(BIN); await P.run(`files("enter", ${at(deep)}, ${down}); files("over", ${at(deep)}, ${down}); files("drop", ${at(deep)}, ${down})`); await wait(300); return (await calls(P, "trash_take")).length > before; };
  check(!(await eaten(130)) && !(await eaten(100)) && (await eaten(40)) && (await eaten(2)), `${side}: a file dropped beside the bin, over other windows, is not deleted`);
  await P.run(`files("enter", ${x}, ${first - 20}); files("drop", ${x}, ${first - 20})`); await wait(300);
  check(same(await last(P, "add_paths"), { paths: ["C:\\a.txt"], index: 0 }), `${side}: a file dropped at the top is pinned first`, JSON.stringify(await last(P, "add_paths")));

  await P.run(`fire("problem", "Na tym dysku nie ma Kosza, więc „zdjęcia z wakacji nad morzem.zip” zniknęłoby na stałe. Nic nie zostało usunięte.")`); await wait(250);
  const word = await box(P, "#label");
  check(depth(word)[0] > depth(glass)[1] && depth(word)[1] <= WIDE && (await P.run(`const l = document.getElementById("label"); return l.scrollHeight <= l.clientHeight && l.scrollWidth <= l.clientWidth`)), `${side}: a long message fits beside the dock`, JSON.stringify(depth(word).map(Math.round)));
  await P.shot(`dock-${side}-problem-dark`);

  // To the bottom and back in a running program: nothing is left of the other edge.
  await P.run(`fire("look", ${JSON.stringify(sideLook("bottom"))})`); await wait(300);
  const flat = await rects(P, ".app"), floor = await box(P, "#shelf");
  check(flat.every((r) => r.y === flat[0].y) && floor.h === 70 && TALL - floor.b === 8 && Math.abs(floor.x + floor.w / 2 - WIDE / 2) < 1 && !(await P.run(`return "side" in document.documentElement.dataset`)), `${side}: back at the bottom the icons lie in a row again`, JSON.stringify([floor.w, floor.h, TALL - floor.b]));
  await P.close();

  // The largest icons and a long name: the label gives way, not the icon.
  const B = await sideDock(side, { items: [{ ...pins[0], name: "Bardzo długa nazwa programu, która i tak się tu nie zmieści" }, pins[2]], running: [], more: { icon: 64, zoom: 2 } });
  await mouse(B, "mouseMoved", ...(await center(B, ".app", 0))); await wait(450);
  const [huge, tip] = [await box(B, ".app"), await box(B, "#label")];
  check(huge.w > 130 && depth(tip)[0] >= depth(huge)[1] + 5 && depth(tip)[1] <= WIDE, `${side}: a long label fits beside the largest icon`, JSON.stringify([...depth(huge), ...depth(tip)].map(Math.round)));
  await B.shot(`dock-${side}-large-dark`);
  await B.close();

  if (side === "left") { // the same for both sides, and this script is long enough
    // Many programs: smaller icons, still in one column on the screen.
    const F = await sideDock(side, { items: Array.from({ length: 22 }, (_, i) => ({ name: `Program ${i}`, target: `C:\\p${i}.exe`, also: [] })), running: [] });
    const crowd = await rects(F, ".app"), long = await box(F, "#shelf");
    check(crowd.length === 23 && crowd.every((r) => r.x === crowd[0].x && r.w >= 30) && long.h <= 1080 - 180, `${side}: 22 programs and the bin fit in one column`, `${Math.round(long.h)} px, icons ${await F.run(`return document.getElementById("shelf").style.getPropertyValue("--icon")`)}`);
    await F.shot(`dock-${side}-many-dark`);
    await F.close();

    const E = await sideDock(side, { items: [], running: [], scheme: "light", trash: { shown: true, full: false } });
    const [empty, hint] = [await box(E, "#shelf"), await box(E, "#hint")];
    check(empty.w === 70 && hint.h > 100 && hint.w <= 60 && hint.b < (await box(E, '[data-kind="trash"]')).y, `${side}: the hint of an empty dock runs along it`, JSON.stringify([empty.w, empty.h, hint.w, hint.h]));
    await E.shot(`dock-${side}-empty-light`);
    await E.close();
  }

  // Window previews stand beside the dock, one under another, and stay on the screen.
  const strip = { left: side === "left" ? 98 : 1450, top: 32, width: 372, height: 1048 };
  const W = await look("preview.html", { place_preview: null, look: sideLook(side) }, "preview", strip.width, strip.height);
  logs.push(W.log);
  const shown = async (middle, count, seq) => {
    const windows = Array.from({ length: count }, (_, id) => ({ id: id + 1, title: `Okno ${id + 1}`, active: !id, width: 1600, height: id ? 900 : 1500 }));
    await W.run(`fire("open", ${JSON.stringify({ seq, fresh: seq === 1, target: `a${seq}`, name: "Notatnik", windows, center: 53, ...strip, below: false, side, middle })})`);
    await wait(250);
    const sent = (await last(W, "place_preview")).placement;
    return { panel: await box(W, "#panel"), cards: await rects(W, ".card"), sent, wall: await W.run(`const { style } = document.querySelector("#panel"); return [style.getPropertyValue("--at-x"), style.getPropertyValue("--at-y")]`) };
  };
  const near = (panel) => (side === "left" ? panel.x : strip.width - panel.r);
  const two = await shown(500, 2, 1);
  check(near(two.panel) === 8 && Math.abs(two.panel.y + two.panel.h / 2 - 500) <= 1 && two.cards[1].y >= two.cards[0].b && two.cards[0].w === two.cards[1].w && two.sent.thumbs.length === 2, `${side}: window previews stand beside their icon, one under another`, JSON.stringify([two.panel, two.cards.length]));
  check(two.sent.shift[0] === -8 * inward && two.sent.shift[1] === 0 && same(two.wall, [`${-strip.left - two.panel.x}px`, `${-strip.top - two.panel.y}px`]), `${side}: previews come from the dock, with the wallpaper in its place`, JSON.stringify([two.sent.shift, two.wall]));
  await W.shot(`dock-${side}-previews-dark`);
  const low = await shown(1000, 3, 2);
  check(low.panel.b <= strip.height - 8 && low.sent.shift[0] === 0 && low.sent.shift[1] < 0, `${side}: at the bottom of the screen previews stay on it and slide along the dock`, JSON.stringify([low.panel, low.sent.shift]));
  const lots = await shown(20, 12, 3);
  check(lots.panel.y === 8 && lots.panel.w <= strip.width - 16 && near(lots.panel) === 8 && !lots.sent.thumbs.length, `${side}: too many windows become a list`, JSON.stringify(lots.panel));
  await W.close();
}

finish();
