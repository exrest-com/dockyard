// The Files window: moving around, both looks, large folders, late answers, trouble and search. Screenshots are f-*.png.
import { end, sleep } from "./preview.mjs"; import { ALT, at, check, CTRL, files, finish, SHIFT } from "./files-disk.mjs";

{ // ---- Dockyard: islands, tiles and cards ----
  const T = await files({ start: { place: at("Pobrane"), select: at("Pobrane", "poranek.jpg") } });
  await T.shot("f-tiles");
  check("opens the given folder with the given file selected", (await T.run(`return [where(), ...picked()].join()`)) === "Pobrane,poranek.jpg");
  const glass = `getComputedStyle(document.body).backgroundPosition.split(", ")[1]`;
  const still = await T.run(`const seen = [${glass}]; fire("own-spot", { monitor: [0, 0], x: 340, y: 210, width: 2560, height: 1440 }); return [...seen, ${glass}]`);
  check("the wallpaper behind the glass moves with the window", still.join() === "-300px -200px,-340px -210px", still);
  const heads = await T.run(`return $$(".roll h2").map((n) => n.textContent)`);
  check("Downloads starts with the newest, in groups by day", heads.join().startsWith("Foldery,Dzisiaj,W tym tygodniu,W tym miesiącu"), heads);
  check("folders know how many things they hold", (await T.run(`return item("Faktury").querySelector("small").textContent`)) === "24 pozycje");
  check("a hidden file is not shown", !(await T.run(`return Boolean(item(".ukryty.txt"))`)));
  check("the details show the size of the picture", (await T.run(`return $1(".side").textContent`)).includes("4032 × 3024"));
  const groups = await T.run(`const { group } = await import("/files-words.js"); const now = new Date(2026, 11, 17, 12); return [[2026, 11, 17, 1], [2026, 11, 16, 23], [2026, 11, 14, 0], [2026, 11, 13, 9], [2026, 10, 30, 9], [2025, 11, 17, 9]].map((d) => group(new Date(...d).getTime(), now))`);
  check("groups: today, yesterday, week, month, earlier by month", groups.join() === "Dzisiaj,Wczoraj,W tym tygodniu,W tym miesiącu,Listopad 2026,Grudzień 2025", groups);
  const numbers = await T.run(`const { bytes, length, above } = await import("/files-words.js"); return [bytes(0), bytes(318 * 1024), bytes(4.2 * 1024 ** 2), bytes(1.1 * 1024 ** 4), length(42), length(3800), above("C:\\\\a\\\\b"), above("C:\\\\a"), above("C:\\\\"), above("\\\\\\\\nas\\\\zdjęcia")]`);
  check("sizes, lengths and the folder above", numbers.join("|") === "0 B|318 KB|4,2 MB|1,1 TB|0:42|1:03:20|C:\\a|C:\\|computer:|computer:", numbers);

  for (const what of ["#up", "#sort", "#seek", '[data-button="minimize"]', '[data-button="close"]', '.place[title="Kosz"]']) { const { x, y } = await T.box(`(window.over = $1('${what}'))`); await T.hover(x, y); await sleep(120); check(`the icon moves under the mouse: ${what}`, await T.run(`return over.querySelector(".i").getAnimations({ subtree: true }).length > 0`)); } // `title` is away while the pointer is there
  { const { x, y } = await T.spot("Faktury"); await T.hover(x, y); await sleep(120); check("so does a folder", await T.run(`return item("Faktury").querySelector(".front").getAnimations().length > 0`)); }
  check("the header drags the window, its buttons and fields do not", (await T.run(`const r = (n) => getComputedStyle(n).getPropertyValue("app-region"); return [$1("header"), $1("#nav"), $1("#back"), $1("#path"), $1("#search"), $1('[data-button="close"]')].map(r).join()`)) === "drag,drag,no-drag,no-drag,no-drag,no-drag", await T.run(`const r = (n) => getComputedStyle(n).getPropertyValue("app-region"); return [$1("header"), $1("#nav"), $1("#back"), $1("#path"), $1("#search")].map(r)`));

  await T.on("Faktury", { count: 2 }); await sleep(150);
  check("a double click opens a folder", (await T.run(`return [where(), $$("#crumbs .crumb").map((n) => n.textContent).join(">")].join()`)) === "Faktury,Ten komputer>Pobrane>Faktury");
  const order = await T.run(`return $$(".it").slice(0, 3).map((n) => n.entry.name)`); check("names in natural order", order.join() === "faktura 1.pdf,faktura 2.pdf,faktura 3.pdf", order);
  await T.key("ArrowUp", ALT); await sleep(100);
  check("up selects the folder we came from", (await T.run(`return [where(), ...picked()].join()`)) === "Pobrane,Faktury");
  await T.tap(`$1("#back")`); await sleep(100); check("back", (await T.run(`return where()`)) === "Faktury");
  await T.click(500, 500, { button: "back" }); await sleep(100); check("the side button of the mouse goes back", (await T.run(`return where()`)) === "Pobrane");
  await T.click(500, 500, { button: "forward" }); await sleep(100); check("and forward", (await T.run(`return where()`)) === "Faktury");
  await T.key("Backspace"); await sleep(100); check("Backspace goes back", (await T.run(`return where()`)) === "Pobrane");
  await T.key("ArrowRight", ALT); await sleep(100); check("Alt+right goes forward", (await T.run(`return where()`)) === "Faktury");
  await T.tap(`$$("#crumbs .crumb")[1]`); await sleep(100); check("a crumb is a way back", (await T.run(`return where()`)) === "Pobrane");

  await T.key("l", CTRL); check("Ctrl+L gives the address to edit", (await T.run(`return [document.activeElement.id, document.activeElement.value].join()`)) === `address,${at("Pobrane")}`);
  await T.type('"D:\\Zapisy"'); await T.key("Enter"); await sleep(150); check("a typed address opens", (await T.run(`return where()`)) === "Zapisy");
  const empty = await T.run(`const p = box($1("#path")); return { x: p.right - 40, y: p.y }`); await T.click(empty.x, empty.y); check("so does a click next to the crumbs", (await T.run(`return document.activeElement.id`)) === "address");
  await T.key("Escape"); check("Escape leaves the address alone", (await T.run(`return $1("#address").hidden && where() === "Zapisy"`)));
  await T.hover(empty.x, empty.y); await T.mouse("mousePressed", empty.x, empty.y); await T.mouse("mouseMoved", empty.x + 30, empty.y); await T.mouse("mouseReleased", empty.x + 30, empty.y); check("pulling the same place moves the window", (await T.run(`return $1("#address").hidden && sent("files_button").at(-1)?.button`)) === "move");

  await T.tap(`$$(".place").find((n) => n.textContent === "Ostatnie")`); await sleep(150); check("Recent", (await T.run(`return where() + $$(".it").length`)) === "Ostatnie8");
  await T.tap(`$1("#crumbs .crumb")`); await T.go("computer:"); check("This computer shows drives with free space", (await T.run(`return $$(".tile").map((n) => n.textContent).join()`)) === "Windows259 GB wolne z 930 GB,Gry1,1 TB wolne z 2 TB", await T.run(`return $$(".tile").map((n) => n.textContent)`)); await T.shot("f-computer");
  await T.go("bin:"); check("an empty bin says so", (await T.run(`return $1(".note").textContent`)) === "Kosz jest pusty.");
  await T.go(at("Zastrzeżone")); check("no access: a sentence and a way out", (await T.run(`return $1(".note").textContent`)) === "Nie masz dostępu do tego folderu.Wróć wyżej" && (await T.run(`return $$("#crumbs .crumb").map((n) => n.textContent).join(">")`)) === "Ten komputer>Windows>Users>Someone>Zastrzeżone"); await T.shot("f-closed");
  await T.tap(`$1(".note button")`); await sleep(200); check("the way out works", (await T.run(`return where()`)) === "Someone");
  await T.go(at("Puste")); check("an empty folder says so", (await T.run(`return $1(".note").textContent`)) === "Ten folder jest pusty.");
  await T.run(`disk.take(disk.HOME + "\\\\Puste"); disk.change(disk.HOME + "\\\\Puste")`); await sleep(150); check("a folder that vanished says so", (await T.run(`return $1(".note").textContent`)).startsWith("Tego folderu już nie ma."));
  await T.tap(`$1(".note button")`); await sleep(200); check("and leads up", (await T.run(`return where()`)) === "Someone");

  // late answers
  await T.run(`slowly[disk.HOME + "\\\\Dokumenty"] = 500; slowly[disk.HOME + "\\\\Muzyka"] = 90; const go = (n) => $$(".place").find((p) => p.textContent === n).click(); go("Dokumenty"); go("Muzyka"); go("Obrazy")`); await sleep(800);
  check("late answers do not replace the last folder", (await T.run(`return [where(), item("Aparat") ? "" : "missing"].join("")`)) === "Obrazy");
  await T.run(`slowly[disk.HOME + "\\\\Obrazy\\\\Rodzina"] = 600; fire("files-go", { path: disk.HOME + "\\\\Obrazy\\\\Rodzina", select: null })`); await sleep(350); const mid = await T.run(`return [where(), $1(".note").textContent].join()`); await sleep(400);
  check("a slow folder says it is loading and then appears", mid === "Rodzina,Wczytuję…" && (await T.run(`return Boolean(item("album 1.jpg"))`)), mid);

  // search
  await T.go(at("Pobrane")); await T.key("f", CTRL); await T.type("gór"); await sleep(450);
  check("search finds files below", (await T.run(`return [$1("#notice").textContent, $$(".it").length > 10].join()`)) === "Wyniki dla „gór”: 29,true", await T.run(`return $1("#notice").textContent`)); await T.shot("f-search");
  await T.run(`window.findWait = 200`); await T.type("y 2"); await sleep(260); await T.type("8"); await sleep(260); await T.run(`fire("files-found", { turn: 1, entries: [{ ...item("góry 28.jpg")?.entry, name: "stary", path: "x" }], done: true, all: true })`); await sleep(500);
  check("old search answers are thrown away", (await T.run(`return $$(".it").map((n) => n.entry.name).join()`)) === "góry 28.jpg", await T.run(`return $$(".it").map((n) => n.entry.name)`));
  await T.key("Escape"); await sleep(120); check("Escape ends the search", (await T.run(`return $1("#notice").hidden && $1("#search").value === "" && Boolean(item("poranek.jpg"))`)));
  await T.run(`window.findWait = 5`); await T.key("f", CTRL); await T.type("nic takiego"); await sleep(350); check("nothing found", (await T.run(`return $1(".note").textContent`)) === "Nic takiego tu nie ma."); await T.key("Escape");

  // a change of look on the way
  await T.on("umowa najmu.pdf"); await T.use("columns");
  check("the other look keeps the folder and the selection", (await T.run(`return [document.documentElement.dataset.explorer, where(), ...picked()].join()`)) === "columns,Pobrane,umowa najmu.pdf"); await T.shot("f-switched");
  await T.use("tiles"); check("and back", (await T.run(`return [document.documentElement.dataset.explorer, where(), ...picked()].join()`)) === "tiles,Pobrane,umowa najmu.pdf");
  const before = await T.run(`return $1(".it").parentNode.isConnected && (window.kept = item("umowa najmu.pdf"), true)`); await T.use("tiles"); check("new colours alone do not rebuild the page", before && (await T.run(`return item("umowa najmu.pdf") === kept`)));
}

{ // ---- five thousand files ----
  const T = await files({ start: { place: at("Pobrane") } });
  for (const [explorer, view] of [["tiles", "grid"], ["tiles", "list"], ["columns", "icons"], ["columns", "gallery"], ["columns", "columns"]]) {
    await T.use(explorer); await T.go("computer:");
    await T.run(`const { setOptions } = await import("/files-state.js"); setOptions({ ${explorer}: "${view}" })`);
    const seen = await T.run(`images.most = 0; const t = performance.now(); fire("files-go", { path: disk.HOME + "\\\\Archiwum", select: null });
      while (!item("skan 1.jpg")) { await new Promise(requestAnimationFrame); if (performance.now() - t > 5000) break; } const ms = Math.round(performance.now() - t);
      const roll = [...document.querySelectorAll(".roll")].find((r) => r.querySelector(".it")?.entry.name.startsWith("skan")), wide = roll.scrollWidth > roll.clientWidth + 5; let worst = 0, most = 0;
      for (let i = 1; i <= 24; i++) { const s = performance.now(); roll[wide ? "scrollLeft" : "scrollTop"] = (i / 24) * 1e7 * (i === 24 ? 1 : (wide ? roll.scrollWidth : roll.scrollHeight) / 1e7); await new Promise(requestAnimationFrame); await new Promise(requestAnimationFrame); worst = Math.max(worst, performance.now() - s); most = Math.max(most, document.querySelectorAll("*").length); }
      await new Promise((r) => setTimeout(r, 250)); return { ms, worst: Math.round(worst), most, end: Boolean(item("skan 5000.jpg")), atOnce: images.most, items: $$(".it").length }`);
    check(`5000 files, ${explorer} ${view}: opens under 400 ms, scrolls, draws only what is seen`, seen.ms < 400 && seen.worst < 90 && seen.most < 1600 && seen.end && seen.atOnce <= 4, seen);
    console.log("     ", JSON.stringify(seen));
  }
  await T.run(`images.asked = 0; fire("files-go", { path: "computer:", select: null })`); await sleep(300);
  check("leaving a folder stops asking for its pictures", (await T.run(`return images.asked`)) <= 4, await T.run(`return images.asked`));
}
finish(); end();
