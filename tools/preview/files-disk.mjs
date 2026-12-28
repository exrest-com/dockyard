// A made-up disk for the Files window. It is a real tree inside the page: copying, moving, deleting and undoing change it,
// so the checks look at the result and not only at the calls. All names are invented.
import { look, sleep, style } from "./preview.mjs";

/** Runs in the page, after the plain fake from preview.mjs. */
function disk({ now, maximized, start, drives }) {
  // A fixed clock, a Thursday at noon, so that the day groups are the same on every run.
  const Real = Date, off = now - Real.now();
  window.Date = class extends Real { constructor(...a) { if (a.length) super(...a); else super(Real.now() + off); } static now() { return Real.now() + off; } };
  const day = 86_400_000;
  const uri = (svg) => "data:image/svg+xml," + encodeURIComponent(svg);
  const scene = (a, b, c, d, sun = "#fff3d6", x = 210, y = 74) => uri(`<svg xmlns="http://www.w3.org/2000/svg" width="640" height="440" viewBox="0 0 320 220" preserveAspectRatio="xMidYMid slice"><defs><linearGradient id="g" x2="0" y2="1"><stop stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient></defs><rect width="320" height="220" fill="url(#g)"/><circle cx="${x}" cy="${y}" r="20" fill="${sun}"/><path d="M0 140 60 92l44 34 52-60 70 74 36-28 58 44v64H0z" fill="${c}"/><path d="M0 172c50-28 92-20 140-6s110 14 180-14v68H0z" fill="${d}"/></svg>`);
  const pics = [scene("#7fb6e8", "#fbd9b0", "#5a7da3", "#2f4a63"), scene("#f7a66b", "#fbe0b8", "#a35d5a", "#4b2f45", "#fff0c9", 110, 96), scene("#a9d8d0", "#e9f3e4", "#5f9b86", "#2e5d52", "#fff", 250, 60), scene("#3c4a86", "#d995a8", "#57407a", "#251f45", "#ffe9d2", 160, 88), scene("#8fd0f2", "#dff3fb", "#3f9ac0", "#e8d3a4", "#fff", 80, 56), scene("#c7b3e8", "#f8dbe6", "#8a74b8", "#4c4377", "#fff", 230, 90)];
  const colors = { pdf: "#5b6ee1", xlsx: "#2f9e6e", zip: "#8a7fb5", docx: "#3f86d6" };
  const sheet = (ext) => uri(`<svg xmlns="http://www.w3.org/2000/svg" width="96" height="120" viewBox="0 0 48 60"><path d="M5 7a5 5 0 0 1 5-5h20l13 13v38a5 5 0 0 1-5 5H10a5 5 0 0 1-5-5z" fill="#f4f5f7"/><path d="M30 2l13 13H34a4 4 0 0 1-4-4z" fill="#cfd4dc"/><path d="M12 22h20M12 28h24M12 34h17" stroke="#b9c0ca" stroke-width="2.200" stroke-linecap="round"/><rect y="40" width="33" height="13" rx="4" fill="${colors[ext] ?? "#77808f"}"/><text x="16.500" y="49.600" font-family="Segoe UI" font-size="8.600" font-weight="700" fill="#fff" text-anchor="middle">${ext.slice(0, 3).toUpperCase()}</text></svg>`);
  const KINDS = { jpg: "Zdjęcie JPG", png: "Obraz PNG", pdf: "Dokument PDF", xlsx: "Arkusz", docx: "Dokument tekstowy", zip: "Archiwum ZIP", mp4: "Film MP4", mp3: "Nagranie MP3", js: "Plik JavaScript", txt: "Tekst", lnk: "Skrót", exe: "Program" };
  let count = 0;
  const file = (name, size, ago = 9, more = {}) => ({ name, size, changed: now - ago * day - 60_000 * ++count, pic: count % 6, ...more });
  const folder = (name, children = [], ago = 20, more = {}) => ({ name, changed: now - ago * day, children, ...more });
  const MB = 1024 * 1024;
  const many = (n, name) => Array.from({ length: n }, (_, i) => file(name(i), 1000 + i, 30 + i / 50, { pic: i % 6 }));
  const root = { children: [
    folder("C:", [folder("Users", [folder("Someone", [
      folder("Pulpit", [file("notatki.txt", 900, 3, { text: "mleko\nchleb\n" }), { ...file("Edytor.lnk", 1200, 40), link: true }]),
      folder("Dokumenty", [folder("Umowy", [file("najem.docx", 21000)]), file("plan.txt", 640, 2, { text: "// plan\n1. Pakowanie\n2. Droga\n" }), file("skrypt.js", 420, 5, { text: "// powitanie\nconst name = \"Ada\";\nfunction hello(n) {\n  return `Cześć ${n}`; // 42\n}\n" })]),
      folder("Pobrane", [
        folder("Zdjęcia z gór", many(28, (i) => `góry ${i + 1}.jpg`), 20, { short: "ZDJCIA~1" }), folder("Faktury", many(24, (i) => `faktura ${i + 1}.pdf`)), folder("Projekt domu", many(9, (i) => `rzut ${i + 1}.pdf`)),
        file("poranek.jpg", 4.2 * MB, 0, { pic: 0, dimensions: [4032, 3024] }), file("umowa najmu.pdf", 318 * 1024, 0), file("zachód słońca.jpg", 3.8 * MB, 0, { pic: 1 }), file("budżet 2027.xlsx", 46 * 1024, 0),
        file("nocny szlak.jpg", 5.1 * MB, 2, { pic: 3 }), file("dolina.mp4", 88 * MB, 2, { pic: 2, duration: 42 }), file("czcionki.zip", 12 * MB, 2), file("lista zakupów.docx", 21 * 1024, 2),
        file("stary bilet.pdf", 90 * 1024, 12), file("raport 10.pdf", 70 * 1024, 50), file("raport 9.pdf", 70 * 1024, 51), file("raport 2.pdf", 70 * 1024, 80), { ...file(".ukryty.txt", 12, 70), hidden: true },
      ]),
      folder("Obrazy", [folder("Aparat", many(12, (i) => `ujęcie ${i + 1}.jpg`)), folder("Ekran"), folder("Rodzina", many(4, (i) => `album ${i + 1}.jpg`)),
        folder("Wakacje 2026", [folder("Film z drona", [file("lot.mp4", 300 * MB, 60, { duration: 312 })]), file("kolacja.jpg", 3 * MB, 60, { pic: 1 }), file("las.jpg", 3 * MB, 60, { pic: 2 }), file("bilety.pdf", 90000, 60), file("miasteczko.jpg", 3 * MB, 60, { pic: 5 }), file("przełęcz.jpg", 3 * MB, 60, { pic: 0 }), file("zatoka.jpg", 6.3 * MB, 123, { pic: 4, dimensions: [4032, 3024] }), file("zmierzch.jpg", 3 * MB, 60, { pic: 3 })]),
        folder("Zapisane"), file("tapeta.png", 2 * MB, 90, { pic: 5 }), file("okładka.jpg", 1 * MB, 90, { pic: 3 })]),
      folder("Muzyka", [file("nocny kurs.mp3", 7 * MB, 30, { duration: 214 })]), folder("Wideo"),
      folder("Archiwum", many(5000, (i) => `skan ${i + 1}.jpg`)), folder("Zastrzeżone", [], 9, { closed: true }), folder("Puste"),
    ])])], 20, { label: "Windows", free: 259 * 1024 ** 3, total: 930 * 1024 ** 3 }),
    folder("D:", [folder("Zapisy", many(3, (i) => `zapis ${i + 1}.zip`)), file("instalator.exe", 60 * MB)], 20, { label: "Gry", free: 1.1 * 1024 ** 4, total: 2 * 1024 ** 4 }),
  ] };
  // `drives`: every kind of a drive. Almost full, on a cable, a stick, one in the network that does not answer, and an empty disc drive.
  const GB = 1024 ** 3;
  if (drives) root.children.push(folder("E:", [folder("Kopie")], 20, { label: "Kopia zapasowa", portable: true, free: 38 * GB, total: 931 * GB }), folder("F:", [file("prezentacja.pdf", 4 * MB)], 20, { label: "Pendrive", kind: "removable", free: 21.4 * GB, total: 57.6 * GB }), folder("G:", [], 20, { kind: "disc" }), folder("Z:", [folder("Wspólne")], 20, { kind: "network", silent: true }));
  const HOME = "C:\\Users\\Someone";
  const bin = [], undo = [];
  const parts = (path) => path.replace(/\\+$/, "").split("\\");
  const child = (at, name) => at?.children?.find((node) => [node.name, node.short].some((each) => each?.toLowerCase() === name.toLowerCase()));
  const find = (path) => parts(path).reduce(child, root);
  const up = (path) => parts(path).slice(0, -1).join("\\") || path;
  const dir = (path) => (path.endsWith(":") ? path + "\\" : path);
  const join = (at, name) => at.replace(/\\+$/, "") + "\\" + name;
  const ext = (name) => (name.includes(".") ? name.split(".").at(-1).toLowerCase() : "");
  const show = (node) => (node.link ? node.name.replace(/\.lnk$/i, "") : node.name);
  const entry = (node, path, place = null) => ({ name: node.label ?? (path.length === 2 ? `Dysk ${path}` : show(node)), path: dir(path), folder: Boolean(node.children), size: node.children ? null : node.size, changed: Math.round(node.changed), kind: node.children ? "Folder plików" : KINDS[ext(node.name)] ?? "Plik", hidden: Boolean(node.hidden), link: Boolean(node.link), place });
  const gone = () => { throw "Tego folderu już nie ma."; };
  function free(at, name) { // like Windows: name, name (2), name (3)
    if (!child(at, name)) return name;
    const dot = at.children && name.lastIndexOf(".") > 0 ? name.lastIndexOf(".") : name.length;
    for (let i = 2; ; i++) { const next = `${name.slice(0, dot)} (${i})${name.slice(dot)}`; if (!child(at, next)) return next; }
  }
  const take = (path) => { const at = find(up(path)), node = find(path); if (!node) throw "Tego pliku już nie ma."; at.children.splice(at.children.indexOf(node), 1); return node; };
  const add = (node, to) => { const at = find(to) ?? gone(); node.name = free(at, node.name); at.children.push(node); return join(to, node.name); };
  const places = () => ({ favorites: [["recent", "Ostatnie", "recent:"], ["desktop", "Pulpit"], ["documents", "Dokumenty"], ["downloads", "Pobrane"], ["pictures", "Obrazy"], ["music", "Muzyka"], ["videos", "Wideo"]].map(([id, name, path]) => ({ id, name, path: path ?? join(HOME, name) })),
    drives: root.children.map(drive), binned: window.quiet ? null : bin.length });
  const drive = (node) => ({ name: node.label ?? `Dysk ${node.name}`, path: node.name + "\\", kind: node.kind ?? "fixed", portable: Boolean(node.portable), free: node.free ?? null, total: node.total ?? null, asked: Boolean(node.silent) });
  const list = (path) => {
    const special = { "recent:": "Ostatnie", "bin:": "Kosz", "computer:": "Ten komputer" }[path];
    if (special) {
      const entries = path === "bin:" ? bin.map(({ node, was, id }) => entry(node, `C:\\$Recycle.Bin\\${id}.${ext(node.name)}`, up(was))) : path === "computer:" ? root.children.map((node) => entry(node, node.name)) : find(join(HOME, "Pobrane")).children.filter((node) => !node.children && node.changed > now - 3 * day).map((node) => entry(node, join(join(HOME, "Pobrane"), node.name), join(HOME, "Pobrane")));
      return { path, name: special, crumbs: [{ name: special, path }], up: path === "computer:" ? null : "computer:", entries, free: null, total: null, writable: false };
    }
    const node = find(path);
    if (!node?.children) gone();
    if (node.closed) throw "Nie masz dostępu do tego folderu.";
    const names = parts(path).map((_, i, all) => find(all.slice(0, i + 1).join("\\")).name), drive = find(names[0]); // long names, even when asked with short ones
    const crumbs = names.map((_, i) => { const at = dir(names.slice(0, i + 1).join("\\")), it = find(at); return { name: it.label ?? it.name, path: at }; });
    return { path: crumbs.at(-1).path, name: crumbs.at(-1).name, crumbs, up: names.length > 1 ? dir(up(path)) : "computer:", entries: node.children.map((each) => entry(each, join(names.join("\\"), each.name))), free: drive.free ?? null, total: drive.total ?? null, writable: true };
  };
  const info = (path) => {
    const binned = bin.find(({ id }) => path.includes(id));
    const node = binned?.node ?? find(path); if (!node) throw "Tego pliku już nie ma.";
    const { name, kind, size, changed } = entry(node, path);
    return { name, path, kind, size, created: Math.round(node.changed) - 2 * day * (node.pic === 4), changed, dimensions: node.dimensions ?? null, duration: node.duration ?? null, items: node.children?.length ?? null, target: node.link ? "C:\\Programy\\Edytor\\edytor.exe" : null };
  };
  const ACTS = {
    copy({ paths, to }) { const there = find(parts(to)[0]); for (const path of paths) there.free -= find(path).size ?? 0; const made = paths.map((path) => add(structuredClone(find(path)), to)); undo.push(() => (made.forEach(take), [])); return [made, `Skopiowano: ${made.length}`]; },
    move({ paths, to }) { const from = paths.map(up), made = paths.map((path) => add(take(path), to)); undo.push(() => made.map((path, i) => add(take(path), from[i]))); return [made, `Przeniesiono: ${made.length}`]; },
    delete({ paths }) { const ids = paths.map((was) => { const id = "R" + ++count; bin.push({ id, was, node: take(was) }); return id; }); undo.push(() => restore(ids)); return [[], `Przeniesiono do Kosza: ${ids.length}`]; },
    rename({ path, name }) { const node = find(path), old = node.name, at = up(path); if (child(find(at), name) && child(find(at), name) !== node) throw "Plik o tej nazwie już tu jest."; node.name = node.link ? name + ".lnk" : name; undo.push(() => { node.name = old; return [join(at, old)]; }); return [[join(at, node.name)], "Zmieniono nazwę"]; },
    folder({ at, name }) { const path = add(folder(name ?? "Nowy folder", [], 0), at); undo.push(() => (take(path), [])); return [[path], "Utworzono folder"]; },
    restore({ paths }) { return [restore(paths.map((path) => bin.find(({ id }) => path.includes("\\" + id + ".") || path.endsWith(id)).id)), "Przywrócono"]; },
    undo() { const back = undo.pop(); if (!back) throw "Nie ma czego cofnąć."; return [back(), null]; },
  };
  const restore = (ids) => ids.map((id) => { const [{ node, was }] = bin.splice(bin.findIndex((each) => each.id === id), 1); return add(node, up(was)); });
  let clip = null, pinned = [], drag = null, hunt = 0;
  const wait = (ms) => new Promise((done) => setTimeout(done, ms));
  window.slowly = {}; // path → milliseconds; late answers of files_list
  window.images = { asked: 0, now: 0, most: 0 };
  const answers = {
    files_start: () => ({ place: start.place ?? null, select: start.select ?? null, options: { tiles: "grid", columns: "columns", sort: "name", down: false, hidden: false, side: true, ...start.options }, places: places() }),
    files_places: async () => { const seen = places(); if (window.counting) await wait(window.counting); return seen; }, files_options: () => null, files_maximized: () => maximized, own_spot: () => ({ monitor: [0, 0], x: 300, y: 200, width: 2560, height: 1440 }), files_watch: () => null,
    async files_list({ path }) { const ms = slowly[path]; let got, bad; try { got = list(path); } catch (e) { bad = e; } if (ms) await wait(ms); if (bad) throw bad; return structuredClone(got); },
    files_info: ({ path }) => info(path), files_text: ({ path }) => { const text = find(path)?.text; return text === undefined ? null : { text, cut: false }; },
    async files_image({ path, size, kind }) {
      images.asked++; images.most = Math.max(images.most, ++images.now); await wait(12); images.now--;
      const node = find(path) ?? bin.find(({ id }) => path.includes(id))?.node; if (!node) throw "Tego pliku już nie ma.";
      if (kind === "icon") return sheet(ext(node.name) || "plik");
      if (!["jpg", "png", "mp4"].includes(ext(node.name))) throw "Bez miniatury.";
      return pics[node.pic];
    },
    async files_find({ path, query, hidden, turn }) {
      const mine = ++hunt; if (!query) return null;
      const hits = [], words = query.toLowerCase().split(/\s+/), queue = path === "computer:" ? root.children.map((drive) => [drive, dir(drive.name)]) : [[find(path), path]];
      while (queue.length) { const [node, at] = queue.shift(); for (const each of node.children) { const where = join(at, each.name); if (words.every((word) => each.name.toLowerCase().includes(word)) && (hidden || !each.hidden)) hits.push(entry(each, where, dir(at))); if (each.children && !each.closed) queue.push([each, where]); } }
      (async () => { for (let i = 0; ; i += 40) { await wait(window.findWait ?? 25); if (mine !== hunt) return; const done = i + 40 >= Math.min(hits.length, 1000); fire("files-found", { turn, entries: hits.slice(i, Math.min(i + 40, 1000)), done, all: hits.length <= 1000 }); if (done) return; } })();
      return null;
    },
    // `acting`: milliseconds an operation takes. `partly`: how many files the next one manages before it stops.
    async files_act({ act }) {
      const some = window.partly; window.partly = undefined;
      if (window.acting) await wait(window.acting);
      const dotted = (act.paths ?? [act.path ?? ""]).find((path) => /[. ]$/.test(path)); if (dotted) throw `Nazwa „${parts(dotted).at(-1)}” kończy się kropką albo spacją. Windows gubi taką końcówkę i mógłby ruszyć inny plik, więc nic nie zostało zmienione.`;
      const [made, text] = ACTS[act.what](some !== undefined && act.paths ? { ...act, paths: act.paths.slice(0, some) } : act);
      return act.what === "undo" && some !== undefined ? { made: [], undo: null, stopped: true } : { made, undo: text, stopped: some !== undefined };
    },
    // `keeps`: how many of the chosen things stay in the bin. `refused`: the answer to the question of Windows is no.
    async files_erase({ paths }) {
      if (window.acting) await wait(window.acting);
      const ids = paths.map((path) => bin.find(({ id }) => path.includes("\\" + id + "."))?.id).filter(Boolean); if (!ids.length) throw "Tego już nie ma w Koszu.";
      const gone = ids.slice(0, ids.length - (window.keeps ?? 0)); for (const id of gone) bin.splice(bin.findIndex((each) => each.id === id), 1);
      return { gone: gone.length, stopped: gone.length < ids.length };
    },
    files_empty: () => { if (!window.refused) { find("C:").free += bin.reduce((sum, { node }) => sum + (node.size ?? 0), 0); bin.length = 0; } return null; },
    files_copy({ paths, cut }) { clip = { paths, cut }; return null; }, files_clipboard: () => clip,
    files_drag: () => new Promise((done) => (drag = done)),
    files_run({ path }) { const node = find(path); return node?.children ? path : null; },
    files_pin({ path }) { pinned = pinned.includes(path) ? pinned.filter((p) => p !== path) : [...pinned, path]; return null; }, files_pinned: ({ path }) => pinned.includes(path),
  };
  const old = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = async (name, args) => { if (!(name in answers)) return old(name, args); calls.push([name, args]); return answers[name](args ?? {}); };
  window.outside = [join("D:", "instalator.exe")];
  (window.chrome ??= {}).webview = { postMessageWithAdditionalObjects: (message, files) => { const turn = Number(/^files-drop (\d+)$/.exec(message)[1]); calls.push(["post", { turn, files: files.length }]); setTimeout(() => fire("files-dropped", { turn, paths: outside }), 30); } };
  window.disk = { find, HOME, bin, list, take, add, file, folder, release: (how = "move") => { drag?.(how); drag = null; }, dragging: () => Boolean(drag), names: (path) => find(path).children.map((node) => node.name), clip: () => clip, change: (path) => fire("files-changed", { paths: [path] }),
    /** A drive that answers late: with a name and numbers, or without them. */
    answer: (name, about = {}) => { const node = find(name); Object.assign(node, { silent: false }, about); fire("files-drive", { path: name + "\\", drive: drive(node) }); },
    plug: (name, about) => { root.children.push(folder(name, [], 0, about)); fire("files-drives", null); }, unplug: (name) => { root.children.splice(root.children.indexOf(find(name)), 1); fire("files-drives", null); } };
}

export const HOME = "C:\\Users\\Someone";
export const at = (...names) => [HOME, ...names].join("\\");
const NOON = new Date(2026, 11, 17, 12, 0).getTime();
export const logs = [];
let bad = 0;
export const check = (name, good, seen) => { if (!good) bad++; console.log(good ? "ok  " : "BAD ", name, good || seen === undefined ? "" : JSON.stringify(seen)); };
export const finish = () => { const errors = logs.flat().filter((line) => !line.includes("favicon")); console.log(errors); process.exitCode = bad || errors.length ? 1 : 0; return process.exitCode; };
const KEYS = { " ": ["Space", 32], Enter: ["Enter", 13], Escape: ["Escape", 27], Delete: ["Delete", 46], Backspace: ["Backspace", 8], Tab: ["Tab", 9], Home: ["Home", 36], End: ["End", 35], PageUp: ["PageUp", 33], PageDown: ["PageDown", 34], ArrowLeft: ["ArrowLeft", 37], ArrowUp: ["ArrowUp", 38], ArrowRight: ["ArrowRight", 39], ArrowDown: ["ArrowDown", 40], F2: ["F2", 113], F3: ["F3", 114], F5: ["F5", 116], F7: ["F7", 118] };
export const [ALT, CTRL, SHIFT] = [1, 2, 8];

/** Opens the window in one of the looks. The mouse and the keys go through the browser protocol. */
export async function files({ look: id = "tiles", w = 1200, h = 726, scheme = "dark", start = {}, maximized = false, drives = false } = {}) {
  const styled = (explorer) => { const own = style(explorer === "columns" ? "macos" : "dockyard"); return { style: own, docked: explorer === "columns", launchpad: explorer === "columns", explorer }; };
  const P = await look("theme.css", { look: styled(id) }, "files", w, h, scheme);
  logs.push(P.log);
  await P.send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: false, screenWidth: 1600, screenHeight: 1000 });
  await P.send("Page.addScriptToEvaluateOnNewDocument", { source: `(${disk})(${JSON.stringify({ now: NOON, maximized, start, drives })})` });
  await P.go((await P.run("return location.href")).replace("theme.css", "files.html"), 700);
  await P.run(`window.$$ = (what) => [...document.querySelectorAll(what)]; window.$1 = (what) => document.querySelector(what);
    window.item = (name, root = document) => [...root.querySelectorAll(".it")].find((n) => n.entry.name === name);
    window.picked = () => $$('.it[aria-selected="true"]').map((n) => n.entry.name);
    window.box = (n) => { const { x, y, width, height } = n.getBoundingClientRect(); return { x: x + width / 2, y: y + height / 2, left: x, top: y, right: x + width, bottom: y + height, w: width, h: height }; };
    window.sent = (name) => calls.filter(([n]) => n === name).map(([, a]) => a);
    window.acts = () => sent("files_act").map((a) => a.act);
    window.where = () => $1("#title").textContent;`);
  const mouse = (type, x, y, more = {}) => P.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1, ...more });
  Object.assign(P, {
    mouse, styled,
    nap: sleep,
    box: (code) => P.run(`return box(${code})`),
    spot: (name) => P.run(`return box(item(${JSON.stringify(name)}))`),
    hover: (x, y) => mouse("mouseMoved", x, y, { button: "none", buttons: 0 }),
    async click(x, y, { button = "left", modifiers = 0, count = 1 } = {}) {
      await P.hover(x, y);
      for (let i = 1; i <= count; i++) { await mouse("mousePressed", x, y, { button, modifiers, clickCount: i, buttons: { left: 1, right: 2, back: 8, forward: 16 }[button] }); await mouse("mouseReleased", x, y, { button, modifiers, clickCount: i }); }
      await sleep(60);
    },
    async on(name, how) { const { x, y } = await P.spot(name); await P.click(x, y, how); },
    async tap(code, how) { const { x, y } = await P.box(code); await P.click(x, y, how); },
    async key(key, modifiers = 0) {
      const [code, number] = KEYS[key] ?? [/[a-z]/i.test(key) ? `Key${key.toUpperCase()}` : key, key.toUpperCase().charCodeAt(0)];
      const text = !(modifiers & (ALT | CTRL)) && (key.length === 1 ? key : key === "Enter" ? "\r" : undefined);
      await P.send("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", key, code, windowsVirtualKeyCode: number, modifiers, ...(text && { text }) });
      await P.send("Input.dispatchKeyEvent", { type: "keyUp", key, code, windowsVirtualKeyCode: number, modifiers }); await sleep(50);
    },
    /** A key held down: the first press and then the repeats Windows sends. */
    async hold(key, modifiers = 0, times = 5) {
      const [code, number] = KEYS[key] ?? [`Key${key.toUpperCase()}`, key.toUpperCase().charCodeAt(0)];
      const text = !(modifiers & (ALT | CTRL)) && (key.length === 1 ? key : key === "Enter" ? "\r" : undefined);
      for (let i = 0; i <= times; i++) { await P.send("Input.dispatchKeyEvent", { type: text ? "keyDown" : "rawKeyDown", key, code, windowsVirtualKeyCode: number, modifiers, autoRepeat: i > 0, ...(text && { text }) }); await sleep(30); }
      await P.send("Input.dispatchKeyEvent", { type: "keyUp", key, code, windowsVirtualKeyCode: number, modifiers }); await sleep(50);
    },
    type: (text) => P.send("Input.insertText", { text }),
    /** Presses on a file and moves until the page asks for a drag. */
    async pull(name, dx = 30) { const { x, y } = await P.spot(name); await P.hover(x, y); await mouse("mousePressed", x, y); for (let i = 1; i <= 6; i++) await mouse("mouseMoved", x + (dx * i) / 6, y + i * 2); await sleep(80); },
    /** A drag over the window, as from the desktop. `mask`: 1 copy, 2 link, 16 move. */
    drag: (type, { x, y }, modifiers = 0, mask = 19) => P.send("Input.dispatchDragEvent", { type, x, y, modifiers, data: { items: [], files: ["C:\\made-up\\file.txt"], dragOperationsMask: mask } }),
    async over(spot, modifiers = 0) { await P.drag("dragEnter", spot, modifiers); await P.drag("dragOver", spot, modifiers); await sleep(40); },
    async drop(spot, modifiers = 0) { await P.over(spot, modifiers); await P.drag("drop", spot, modifiers); await sleep(140); },
    async let(name) { const { x, y } = await P.run(`return { x: innerWidth / 2, y: innerHeight / 2 }`); await P.run(`disk.release(${JSON.stringify(name ?? "move")})`); await mouse("mouseReleased", x, y); await sleep(60); },
    use: async (explorer) => { await P.run(`fire("look", ${JSON.stringify(styled(explorer))})`); await sleep(300); },
    go: async (path) => { await P.run(`fire("files-go", { path: ${JSON.stringify(path)}, select: null })`); await sleep(200); },
  });
  return P;
}
