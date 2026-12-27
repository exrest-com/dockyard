// The side panel of the Files window: groups that fold, drives of every kind with their space, the bin with a number. Screenshots are fs-*.png.
import { end } from "./preview.mjs"; import { at, check, files, finish } from "./files-disk.mjs";
const D = (letter) => `$$(".drive").find((n) => n.path === "${letter}:\\\\")`;

for (const look of ["tiles", "columns"]) {
  const T = await files({ look, h: 760, drives: true, start: { place: at("Pobrane") } });
  const say = (text) => `${look}: ${text}`;
  const same = (name, seen, wanted) => check(say(name), JSON.stringify(seen) === JSON.stringify(wanted), seen);
  const drives = () => T.run(`return $$(".drive").map((n) => [...n.querySelectorAll(".words, .letter, .room, .low")].filter((each) => each.offsetWidth).map((each) => each.textContent).join("|"))`);
  const asked = () => T.run(`return sent("files_places").length`);
  await T.shot(`fs-${look}`);

  // ---- what a drive says ----
  same("every drive says what it is called and how much is left, a silent one is there at once", await drives(), ["Windows|C:|259 GB wolne z 930 GB", "Gry|D:|1,1 TB wolne z 2 TB", "Kopia zapasowa|E:|38 GB wolne z 931 GB|Mało miejsca", "Pendrive|F:|21 GB wolne z 58 GB", "Dysk G:|bez płyty", "Dysk Z:|sprawdzam…"]);
  same("the bar is as long as the used part, and is not there without numbers", await T.run(`return $$(".drive").map((n) => { const bar = n.querySelector(".meter"); return bar.offsetWidth ? Math.round((bar.firstChild.offsetWidth / bar.offsetWidth) * 100) : null; })`), [72, 45, 96, 63, null, null]);
  const colours = await T.run(`const of = (n) => [getComputedStyle(n.querySelector(".meter i")).backgroundColor, getComputedStyle(n.querySelector(".room")).fontWeight]; const probe = document.body.appendChild(document.createElement("i")); const colour = (v) => (probe.style.color = v, getComputedStyle(probe).color); const all = { full: of(${D("E")}), usual: of(${D("C")}), text: colour("var(--text)"), accent: colour("var(--accent)") }; probe.remove(); return all`);
  check(say("little space: bold and in the colour of the text, not of the style"), colours.full.join() === `${colours.text},700` && colours.usual.join() === `${colours.accent},400`, colours);
  const hint = await T.run(`return ${D("C")}.title.replace(/\\s/g, " ")`);
  check(say("the hint has exact numbers"), hint === "Windows (C:) Dysk lokalny Wolne: 259 GB (278 099 132 416 B) Zajęte: 671 GB (720 480 763 904 B), 72% Razem: 930 GB (998 579 896 320 B)", hint);
  check(say("every kind has its own drawing"), (await T.run(`return new Set($$(".drive > .i").map((n) => n.innerHTML)).size`)) === 5);
  const still = []; for (const n of await T.run(`return $$(".place").map((_, i) => i)`)) { await T.run(`$$(".place")[${n}].scrollIntoView({ block: "nearest" })`); const { x, y } = await T.box(`$$(".place")[${n}]`); await T.hover(x, y); await T.nap(50); if (!(await T.run(`return $$(".place")[${n}].querySelector(".i").getAnimations({ subtree: true }).some((a) => a.animationName)`))) still.push(n); }
  same("every icon moves under the pointer", still, []); await T.run(`$1("#places").scrollTop = 0`);

  // ---- late answers ----
  await T.run(`window.kept = ${D("Z")}; disk.answer("Z:", { free: 3 * 1024 ** 4, total: 8 * 1024 ** 4 })`);
  same("a late answer fills the drive in, in the same place", [(await drives()).at(-1), await T.run(`return kept.isConnected`)], ["Dysk Z:|3 TB wolne z 8 TB", true]);
  await T.run(`disk.answer("Z:", { label: "Wspólny" })`); same("a late name comes too", (await drives()).at(-1), "Wspólny|Z:|3 TB wolne z 8 TB");
  await T.run(`disk.answer("Z:", { label: undefined, free: null, total: null })`); same("and so does a failure", (await drives()).at(-1), "Dysk Z:|nie odpowiada");
  const raced = await T.run(`const { readPlaces, state } = await import("/files-state.js"); const old = structuredClone(state.places); old.drives.at(-1).asked = true;
    const slow = readPlaces(() => new Promise((done) => setTimeout(done, 60, old))); disk.answer("Z:", { free: 1024 ** 4, total: 2 * 1024 ** 4 }); await slow; const kept = state.places.drives.at(-1).free;
    const first = readPlaces(() => new Promise((done) => setTimeout(done, 80, { ...old, drives: [] }))), second = readPlaces(); await Promise.all([first, second]); return [kept / 1024 ** 4, state.places.drives.length]`);
  same("an answer faster than the list is not lost, and an old list does not replace a new one", raced, [1, 6]);

  // ---- the numbers follow, without asking all the time ----
  const before = await asked(); await T.nap(2500); same("nobody asks when nothing happens", await asked(), before);
  const spot = await T.box(D("D")); await T.hover(spot.x, spot.y); await T.mouse("mousePressed", spot.x, spot.y); await T.run(`disk.find("C:").free -= 5 * 1024 ** 3; const { readPlaces } = await import("/files-state.js"); await readPlaces()`); await T.mouse("mouseReleased", spot.x, spot.y); await T.nap(200);
  same("numbers that change in the middle of a click do not take the click away", [await T.run(`return where()`), (await drives())[0], await T.run(`return ${D("D")}.ariaCurrent`)], ["Gry", "Windows|C:|254 GB wolne z 930 GB", "true"]);
  await T.go(at("Pobrane")); await T.run(`disk.find("E:").free = 1.004 * 1024 ** 3; window.outside = [disk.HOME + "\\\\Pobrane\\\\dolina.mp4"]`);
  await T.on("dolina.mp4"); await T.pull("dolina.mp4"); await T.over(await T.box(D("E"))); const over = await T.run(`return [${D("E")}.classList.contains("over"), $1("#hint").textContent]`); await T.drop(await T.box(D("E"))); await T.let("copy"); await T.nap(150);
  same("files can still be dropped on a drive, and its number goes down", [over, (await T.run(`return disk.names("E:\\\\")`)).at(-1), (await drives())[2]], [[true, "Kopiuj do „E:”"], "dolina.mp4", "Kopia zapasowa|E:|940 MB wolne z 931 GB|Mało miejsca"]);
  await T.run(`disk.find("C:").free = 200 * 1024 ** 3; disk.change(disk.HOME + "\\\\Pobrane")`); await T.nap(150); same("a folder that changed brings the free space of its drive along", (await drives())[0], "Windows|C:|200 GB wolne z 930 GB");
  const once = await asked(); await T.run(`disk.plug("H:", { label: "Aparat", kind: "removable", free: 1024 ** 3, total: 64 * 1024 ** 3 }); fire("files-drives", null); fire("files-drives", null)`); await T.nap(500);
  same("a plugged drive appears after one question", [(await drives()).at(-1), (await asked()) - once], ["Aparat|H:|1 GB wolne z 64 GB|Mało miejsca", 1]);
  await T.run(`disk.unplug("H:")`); await T.nap(500); same("and goes away", (await drives()).length, 6);
  await T.run(`fire("files-drive", { path: "F:\\\\", drive: null })`); same("so does a reader that turned out to be empty", (await drives()).length, 5);
  await T.run(`disk.answer("F:")`); same("a card put into it comes back to its place, although it answers late", [(await drives()).length, (await drives())[3].split("|")[1]], [6, "F:"]); await T.run(`const { readPlaces } = await import("/files-state.js"); await readPlaces()`);
  await T.go("computer:"); await T.run(`const { setOptions, state } = await import("/files-state.js"); window.was = { ...state.options }; setOptions({ columns: "icons" }); window.counting = 250`);
  await T.run(`disk.plug("H:", { label: "Aparat", kind: "removable", free: 1024 ** 3, total: 64 * 1024 ** 3 })`); await T.nap(900);
  same("a drive plugged in while all drives are shown comes to both lists, whichever is first", [(await drives()).at(-1), await T.run(`const node = $$(".it").find((n) => n.title.includes("H:") || n.textContent.includes("Aparat")); return Boolean(node?.querySelector(".meter") && node.querySelector("small")?.textContent)`)], ["Aparat|H:|1 GB wolne z 64 GB|Mało miejsca", true]);
  await T.run(`window.counting = 0; disk.unplug("H:"); const { setOptions } = await import("/files-state.js"); setOptions(window.was)`); await T.nap(500); await T.go(at("Pobrane"));

  // ---- the bin ----
  const count = () => T.run(`const n = $1(".count"); return n.hidden ? "" : n.textContent`);
  same("an empty bin has no number", await count(), ""); await T.on("poranek.jpg"); await T.key("Delete"); await T.nap(150); same("a full one has", await count(), "1");
  await T.run(`fire("files-bin", { count: 1240 })`); same("the program tells it by itself", (await count()).replace(/\s/g, ""), "1240"); await T.run(`fire("files-bin", { count: null })`); same("when nobody knows, there is no number", await count(), "");
  await T.go("bin:"); same("the open bin knows how much it holds", await count(), "1"); await T.tap(`$$("#binned button").find((n) => n.textContent === "Opróżnij Kosz")`); await T.nap(150); same("and emptied it has none, and its drive has more space", [await count(), await T.run(`const { state } = await import("/files-state.js"); return state.places.drives[0].free > 200 * 1024 ** 3`)], ["", true]); await T.go(at("Pobrane"));

  // ---- groups ----
  const groups = () => T.run(`return $$(".fold-up").map((n) => n.textContent + (n.ariaExpanded === "true" ? "" : " –") + (n.closest(".group").classList.contains("here") ? " *" : ""))`);
  const other = look === "tiles" ? [] : ["Inne"], first = look === "tiles" ? "Miejsca" : "Ulubione";
  same("the groups have headings", await groups(), [first, "Dyski", ...other]);
  await T.tap(`$$(".fold-up")[0]`); same("a click folds a group, and its heading says that we are inside", [await groups(), await T.run(`return [sent("files_options").at(-1).options.folded, $$(".place").filter((n) => n.offsetWidth).length]`)], [[`${first} – *`, "Dyski", ...other], [["places"], look === "tiles" ? 7 : 8]]); await T.shot(`fs-folded-${look}`);
  await T.go("D:\\"); same("not when we are elsewhere", (await groups())[0], `${first} –`); await T.run(`$$(".fold-up")[0].focus()`); await T.key("Enter"); same("the keyboard unfolds it", (await groups())[0], first);
  await T.go("C:\\Users"); same("the drive we are on is marked", await T.run(`return $$('.place[aria-current="true"]').map((n) => n.path)`), ["C:\\"]);

  // ---- the list of drives ----
  await T.run(`disk.find("E:").free = 38 * 1024 ** 3`); await T.run(`const { readPlaces, setOptions } = await import("/files-state.js"); await readPlaces(); setOptions({ columns: "icons" })`); await T.go("computer:"); await T.nap(200); await T.shot(`fs-computer-${look}`);
  same("the drives of this computer say the same", await T.run(`return $$(".it").slice(1, 5).map((n) => [n.querySelector(".name").textContent, n.querySelector(".name").dataset.letter, n.querySelector("small").textContent.replace("\\n", ", "), Boolean(n.querySelector(".meter")?.offsetWidth)].join("|"))`), ["Gry|D:|1,1 TB wolne z 2 TB|true", "Kopia zapasowa|E:|Mało miejsca, 38 GB wolne z 931 GB|true", "Pendrive|F:|21 GB wolne z 58 GB|true", "Dysk G:||bez płyty|false"]);
  await T.on("Gry"); await T.run(`window.kept = item("Gry"); disk.find("D:").free = 1024 ** 4; const { readPlaces } = await import("/files-state.js"); await readPlaces()`); same("and follow without being built again", await T.run(`return [kept.isConnected, kept.querySelector("small").textContent, ...picked()]`), [true, "1 TB wolne z 2 TB", "Gry"]);
  await T.on("Gry", { count: 2 }); await T.nap(200); same("a double click opens one", await T.run(`return where()`), "Gry");
}

{ // ---- how it starts, the light theme and the smallest window ----
  const F = await files({ drives: true, start: { place: at("Pobrane"), options: { folded: ["drives"] } } });
  check("what was folded stays folded", (await F.run(`return $$(".drive").filter((n) => n.offsetWidth).length`)) === 0 && (await F.run(`return $$(".place").length`)) === 14);
  for (const look of ["tiles", "columns"]) {
    const L = await files({ look, scheme: "light", h: 760, drives: true, start: { place: at("Pobrane") } }); await L.shot(`fs-${look}-light`);
    const S = await files({ look, w: 760, h: 480, drives: true, start: { place: at("Pobrane") } }); await S.shot(`fs-${look}-small`);
    const wide = await S.run(`const p = $1("#places"), edge = box(p).right; return [p.scrollWidth <= p.clientWidth, ...$$("#places button, #places small, #places .meter").filter((n) => n.offsetWidth && box(n).right > edge - 6).map((n) => n.textContent)]`);
    check(`${look}: nothing sticks out of the narrow panel`, wide.length === 1 && wide[0], wide);
    const cut = await S.run(`return $$(".room").filter((n) => n.scrollWidth > n.clientWidth).map((n) => n.textContent)`); check(`${look}: and the numbers fit in it`, !cut.length, cut);
    await S.run(`$1("#places").scrollTop = 1e4`); check(`${look}: the bin can be reached by scrolling`, await S.run(`const n = $$(".place").at(-1); return n.path === "bin:" && box(n).bottom <= box($1("#places")).bottom + 1`));
  }
}
finish(); end();
