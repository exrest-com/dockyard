/** Okno „Pliki”: jedna strona, dwa wyglądy. Tu jest rama okna, panel boczny, ścieżka i klawiatura; resztę robią pliki files-*.js. */
import { followWallpaper, settle } from "./behind.js";
import { el, invoke, label, listen, onLook } from "./common.js";
import { t } from "./words.js";
import { plain } from "./match.js";
import { checkCut, copy, copyPath, empty, erase, newFolder, open, paste, properties, restore, say, share, startNaming, toggleHidden, trash, undo } from "./files-acts.js";
import { icon } from "./files-art.js";
import { listenDrops } from "./files-drag.js";
import { closePeek, createInfo, isPeeking, peek, togglePeek } from "./files-info.js";
import { closeMenu, forShortcut, isMenu, menuAt, showMenu, sortItems, viewsOf } from "./files-menu.js";
import { back, canBack, canNext, choose, chosen, entriesOf, found, go, listing, mode, next, onTell, readPlaces, refresh, seek, seekFirst, setOptions, state, tell, trouble, up, upper } from "./files-state.js";
import { giveUp, isAsking } from "./files-sure.js";
import { active, draw, meter, press, reveal } from "./files-view.js";
import "./lights.js";
import { BIN, bytes, COMPUTER, isSpecial, nameOf, quoted, RECENT, said, same, steps, things, under } from "./files-words.js";

const $ = (id) => document.getElementById(id);
const root = document.documentElement;
const ours = { target: { kind: "AnyLabel", label } };
const wide = matchMedia("(min-width: 980px)"); // węziej panel szczegółów oddaje miejsce plikom
const side = createInfo("side");
$("middle").after(side.node);

for (const [id, shape] of Object.entries({ back: "back", next: "next", up: "up", seek: "search", clear: "close", sort: "sort", share: "share" })) $(id).innerHTML = icon(shape);

/* ---- panel boczny ---- */

const DRIVES = { fixed: "drive", removable: "removable", network: "network", disc: "disc" };

function placeButton(place, shape, extra = null) {
  const node = el("button", "place", { title: place.name, innerHTML: icon(shape) });
  node.append(el("span", "words", { textContent: place.name }));
  if (extra) node.append(...extra);
  node.drop = () => place.path;
  node.path = place.path;
  node.addEventListener("click", () => {
    $("search").value = "";
    if (same(place.path, state.path) && !state.find) return refresh();
    go(place.path, { root: place.path });
  });
  node.addEventListener("contextmenu", ({ clientX, clientY }) => showMenu(forShortcut(place), clientX, clientY));
  return node;
}

function drawPlaces() {
  const { favorites, drives } = state.places;
  const tiles = state.look === "tiles";
  const title = (textContent) => el("h2", "", { textContent });
  const room = (drive) => tiles && drive.total ? [el("small", "", { textContent: bytes(drive.free), title: t("Wolne miejsce", "Free space") }), meter(drive)] : null;
  const bin = placeButton({ name: t("Kosz", "Recycle Bin"), path: BIN }, "bin");
  $("places").replaceChildren(
    title(tiles ? t("Miejsca", "Places") : t("Ulubione", "Favourites")),
    ...favorites.map((place) => placeButton(place, place.id)),
    title(t("Dyski", "Drives")),
    ...drives.map((drive) => placeButton(drive, DRIVES[drive.kind] ?? "drive", room(drive))),
    ...(tiles ? [el("span", "fill")] : [title(t("Inne", "Other")), placeButton({ name: t("Ten komputer", "This PC"), path: COMPUTER }, "computer")]),
    bin,
  );
}

/** Podświetla miejsce, w którym leży otwarty folder. */
function markPlace() {
  const list = [...$("places").querySelectorAll(".place")];
  const near = list.filter((node) => under(node.path, state.path)).sort((a, b) => b.path.length - a.path.length)[0];
  for (const node of list) node.ariaCurrent = String(node === near);
}

/* ---- ścieżka ---- */

/** W wyglądzie Dockyard droga jest krótka i zaczyna się od miejsca z panelu; w macOS pełna, od dysku. */
function crumbs() {
  const place = listing();
  if (isSpecial(state.path)) return [{ name: place?.name ?? nameOf(state.path), path: state.path }];
  const full = place?.crumbs ?? steps(state.path).map((step) => ({ ...step, name: state.places.drives.find((drive) => same(drive.path, step.path))?.name ?? step.name })); // folderu bez dostępu program nie opisze
  if (state.look === "columns") return full;
  const computer = { name: t("Ten komputer", "This PC"), path: COMPUTER };
  const near = state.places.favorites.filter((each) => under(each.path, state.path)).sort((a, b) => b.path.length - a.path.length)[0];
  const from = near ? full.findIndex((crumb) => same(crumb.path, near.path)) : -1;
  return [computer, ...(from < 0 ? full : [{ ...full[from], name: near.name }, ...full.slice(from + 1)])];
}

function drawPath() {
  const list = crumbs();
  const node = $("crumbs");
  const first = { [RECENT]: "recent", [BIN]: "bin", [COMPUTER]: "home" }[state.path] ?? (state.look === "tiles" ? "home" : "drive");
  const link = (crumb) => {
    const button = el("button", "crumb", { textContent: crumb.name, title: isSpecial(crumb.path) ? crumb.name : crumb.path });
    if (same(crumb.path, state.path)) button.ariaCurrent = "page";
    button.drop = () => crumb.path;
    button.addEventListener("click", () => go(crumb.path, { select: list[list.indexOf(crumb) + 1] ? [list[list.indexOf(crumb) + 1].path] : null }));
    button.addEventListener("contextmenu", ({ clientX, clientY }) => showMenu(forShortcut(crumb), clientX, clientY));
    return button;
  };
  /** Gdy brakuje miejsca, „Ten komputer” zostaje samą ikoną (`tight`), a środek drogi chowa się pod kropkami. */
  const write = (tight, hidden) => {
    const shown = [];
    list.forEach((crumb, i) => {
      if (i > 0 && i <= hidden) {
        if (i > 1) return;
        const more = el("button", "crumb more", { innerHTML: icon("dots"), title: t("Foldery pomiędzy", "Folders in between"), ariaLabel: t("Foldery pomiędzy", "Folders in between") });
        more.addEventListener("click", () => {
          const box = more.getBoundingClientRect();
          showMenu(list.slice(1, hidden + 1).map(({ name, path }) => ({ text: name, run: () => go(path) })), box.left, state.look === "tiles" ? box.bottom + 6 : box.top - 6 - hidden * 32);
        });
        return shown.push(icon("next"), more);
      }
      if (i || !tight) return shown.push(i ? icon("next") : icon(first), link(crumb));
      const home = link(crumb);
      home.innerHTML = icon(first);
      home.ariaLabel = crumb.name;
      home.classList.add("more");
      shown.push(home);
    });
    node.replaceChildren();
    for (const part of shown) typeof part === "string" ? node.insertAdjacentHTML("beforeend", part) : node.append(part);
  };
  const ways = [[false, 0]];
  if (state.look === "tiles" && list.length > 1) ways.push([true, 0]);
  for (let hidden = 1; hidden < list.length - 1; hidden++) ways.push([state.look === "tiles", hidden]);
  for (const way of ways) {
    write(...way);
    // Nazwa tego folderu, na końcu, skraca się dopiero wtedy, gdy wszystko przed nią już się schowało.
    if ([node, node.lastElementChild].every((part) => part.scrollWidth <= part.clientWidth)) break;
  }
}

function edit() {
  const field = $("address");
  if (!field.hidden) return field.select();
  field.hidden = false;
  $("crumbs").hidden = true;
  field.value = isSpecial(state.path) ? "" : state.path;
  field.focus();
  field.select();
}

function endEdit() {
  $("address").hidden = true;
  $("crumbs").hidden = false;
}

$("address").addEventListener("blur", endEdit);
$("address").addEventListener("keydown", (event) => {
  event.stopPropagation();
  if (event.key !== "Enter" && event.key !== "Escape") return;
  event.preventDefault();
  const path = event.target.value.trim().replace(/^"(.*)"$/, "$1");
  endEdit();
  active()?.pane.roll.focus();
  if (event.key === "Enter" && path) go(path);
});

/** Puste miejsce ścieżki: klik otwiera pole, a pociągnięcie przesuwa okno, bo tu chwyta się je najczęściej. */
$("path").addEventListener("pointerdown", (event) => {
  if (event.button || event.target.closest("button, input")) return;
  const move = ({ clientX, clientY }) => {
    if (Math.hypot(clientX - event.clientX, clientY - event.clientY) < 5) return;
    stop();
    invoke("files_button", { button: "move" }).catch(() => {});
  };
  const stop = () => {
    removeEventListener("pointermove", move);
    removeEventListener("pointerup", done);
  };
  const done = () => {
    stop();
    edit();
  };
  addEventListener("pointermove", move);
  addEventListener("pointerup", done);
});

/* ---- nagłówek i stopka ---- */

function drawViews() {
  const now = mode(); // wyniki szukania zamiast kolumn są listą
  $("views").replaceChildren(...viewsOf(state.look).map(({ id, text }) => {
    const node = el("button", "round", { role: "radio", title: text, ariaLabel: text, ariaChecked: String(id === now), innerHTML: icon(id === "icons" ? "grid" : id), tabIndex: id === now ? 0 : -1 });
    node.addEventListener("click", () => setOptions({ [state.look]: id }));
    return node;
  }));
}

$("views").addEventListener("keydown", (event) => {
  const by = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
  if (!by) return;
  event.stopPropagation();
  const all = [...$("views").children];
  const to = (all.indexOf(document.activeElement) + by + all.length) % all.length;
  all[to].click();
  $("views").children[to].focus();
});

function drawHeader() {
  const place = listing();
  const name = place?.name ?? nameOf(state.path);
  $("title").textContent = $("title").title = name;
  document.title = name ? t(`${name} – Pliki`, `${name} – Files`) : t("Pliki", "Files");
  $("back").disabled = !canBack() && !state.find;
  $("next").disabled = !canNext();
  $("up").disabled = !upper();
  $("search").placeholder = t(`Szukaj: ${name}`, `Search ${name}`);
  if (!state.find && document.activeElement !== $("search")) $("search").value = "";
  drawFind();
  drawPath();
  markPlace();
}

function drawFind() {
  const text = $("search").value;
  $("clear").hidden = !text;
  $("find").classList.toggle("on", Boolean(text));
  const { find } = state;
  $("notice").hidden = !find;
  if (!find) return;
  const many = find.fresh ? 0 : find.entries.length;
  const words = [t(`Wyniki dla ${quoted(find.query)}`, `Results for ${quoted(find.query)}`)];
  if (!find.done) words.push(many ? t(`na razie ${many}, szukam dalej…`, `${many} so far, still searching…`) : t("szukam…", "searching…"));
  else words.push(find.all ? String(many) : t(`pierwsze ${many}. Dopisz coś, żeby zawęzić`, `first ${many}. Add more to narrow it down`));
  $("notice").textContent = words.join(": ");
}

/** Pasek nad Koszem: co jest zaznaczone i co da się z tym zrobić. */
const binned = (() => {
  const [words, some] = [el("span", "words"), el("span", "some")];
  const button = (text, action) => {
    const node = el("button", "plain", { textContent: text });
    node.addEventListener("click", () => action());
    return node;
  };
  some.append(button(t("Przywróć", "Restore"), restore), button(t("Usuń na zawsze", "Delete permanently"), erase));
  $("binned").append(words, some, button(t("Opróżnij Kosz", "Empty Recycle Bin"), empty));
  return { words, some };
})();

function drawBin(place, chosen) {
  const none = state.path !== BIN || !place?.entries.length || Boolean(trouble());
  $("binned").hidden = none;
  if (none) return;
  const all = place.entries.length; // cały Kosz, także przy szukaniu i z ukrytymi, bo tyle zabierze opróżnienie
  binned.words.textContent = chosen.length ? t(`Zaznaczono ${chosen.length} z ${all}`, `${chosen.length} of ${all} selected`) : things(all);
  binned.some.hidden = !chosen.length;
}

function drawStatus() {
  const place = listing();
  const some = chosen();
  drawBin(place, some);
  $("share").disabled = !some.some((entry) => !entry.folder) || state.path === BIN;
  if (wide.matches && state.look === "tiles" && state.options.side) side.show(some);
  if (!place || trouble()) return void ($("status").textContent = "");
  const all = entriesOf().length;
  const size = some.reduce((sum, entry) => sum + (entry.size ?? 0), 0);
  const words = some.length > 1 || (some.length && !some[0].folder)
    ? [t(`Zaznaczono ${some.length} z ${all}`, `${some.length} of ${all} selected`), size && bytes(size)]
    : [things(all), place.free !== null && t(`${bytes(place.free)} wolne`, `${bytes(place.free)} free`)];
  $("status").textContent = words.filter(Boolean).join(", ");
}

/* ---- wygląd ---- */

function drawLook() {
  const columns = state.look === "columns";
  root.dataset.explorer = state.look;
  document.querySelector("footer").prepend(...(columns ? [$("path")] : []));
  if (!columns) $("title").after($("path"));
  // Przyciski okna stoją tam, gdzie w danym stylu szuka ich ręka.
  $("frame").classList.toggle("lights", columns);
  for (const id of columns ? ["close", "minimize", "maximize"] : ["minimize", "maximize", "close"]) $("frame").append(document.querySelector(`[data-button="${id}"]`));
  drawSide();
  drawPlaces();
  drawViews();
}

function drawSide() {
  side.node.hidden = state.look !== "tiles" || !state.options.side || !wide.matches;
  root.classList.toggle("aside", !side.node.hidden);
}

wide.addEventListener("change", () => {
  drawSide();
  drawStatus();
});

onTell((what) => {
  if (what === "look") drawLook();
  if (what === "places") {
    drawPlaces();
    markPlace();
  }
  if (what === "options") drawSide();
  if (what === "options" || what === "place") drawViews();
  draw(what);
  if (["place", "look", "list", "options"].includes(what) && state.path) drawHeader();
  drawStatus();
  if (what === "choice" && isPeeking()) peek();
});

/* ---- przyciski ---- */

for (const node of document.querySelectorAll("#frame button")) node.addEventListener("click", () => invoke("files_button", { button: node.dataset.button }));

async function frame() {
  const full = await invoke("files_maximized").catch(() => false);
  root.classList.toggle("full", Boolean(full));
  const button = document.querySelector('[data-button="maximize"]');
  button.innerHTML = icon(full ? "restore" : "maximize");
  button.title = button.ariaLabel = full ? t("Przywróć rozmiar", "Restore size") : t("Powiększ na cały ekran", "Maximise to full screen");
}
document.querySelector('[data-button="minimize"]').innerHTML = icon("minimize");
document.querySelector('[data-button="close"]').innerHTML = icon("close");

let sized = 0;
addEventListener("resize", () => {
  clearTimeout(sized);
  sized = setTimeout(() => {
    frame();
    settle();
    if (state.path) drawPath();
  }, 80);
});

function endFind() {
  $("search").value = "";
  seek("");
  drawFind();
  active()?.pane.roll.focus({ preventScroll: true });
}

const goBack = () => (state.find ? endFind() : back());
$("back").addEventListener("click", goBack);
$("next").addEventListener("click", next);
$("up").addEventListener("click", up);
$("share").addEventListener("click", () => share());
$("clear").addEventListener("click", endFind);
$("seek").addEventListener("click", () => $("search").focus());
$("search").addEventListener("input", () => {
  seek($("search").value);
  drawFind();
});
/** Z pola szukania na listę, gdy tylko są na niej wyniki tego, co wpisano. */
function leaveSearch() {
  const enter = () => {
    if (document.activeElement !== $("search")) return;
    active()?.pane.roll.focus({ preventScroll: true });
    reveal();
  };
  if ($("search").value.trim()) return seekFirst($("search").value, enter);
  if (!entriesOf().length) return;
  if (!chosen().length) choose([entriesOf()[0].path]);
  enter();
}
$("search").addEventListener("keydown", (event) => {
  event.stopPropagation();
  if (event.key === "Escape") endFind();
  else if (event.key === "Enter" || event.key === "ArrowDown") event.repeat || leaveSearch();
  else return;
  event.preventDefault();
});
$("sort").addEventListener("click", () => {
  const box = $("sort").getBoundingClientRect();
  showMenu(sortItems(), box.left, box.bottom + 8);
});

/* ---- klawiatura ---- */

let typed = "";
let typedAt = 0;
/** Pisanie pierwszych liter; ta sama litera kilka razy przechodzi po kolejnych plikach. */
function type(letter) {
  const now = performance.now();
  typed = now - typedAt < 800 ? typed + letter : letter;
  typedAt = now;
  const entries = entriesOf();
  const wanted = plain([...typed].every((each) => each === typed[0]) ? typed[0] : typed);
  const at = entries.findIndex((entry) => entry.path === state.cursor);
  const from = typed.length === 1 || wanted.length === 1 ? at + 1 : Math.max(0, at);
  for (let i = 0; i < entries.length; i++) {
    const entry = entries[(from + i) % entries.length];
    if (!plain(entry.name).startsWith(wanted)) continue;
    choose([entry.path]);
    return reveal();
  }
}

const paths = () => (chosen().length ? chosen().map((entry) => entry.path) : isSpecial(state.path) ? [] : [state.path]);
const WITH_CTRL = {
  a: () => choose(entriesOf().map((entry) => entry.path), state.cursor),
  c: () => copy(), x: () => copy(chosen(), true), v: () => paste(), z: undo,
  e: () => $("search").focus(), l: edit, h: toggleHidden, w: () => invoke("files_button", { button: "close" }),
};
const WITH_ALT = {
  arrowleft: goBack, arrowright: next, arrowup: up, d: edit, enter: () => paths().length && properties(paths()),
  p: () => state.look === "tiles" && setOptions({ side: !state.options.side }),
};
const ALONE = {
  enter: () => open(), delete: () => trash(), f2: () => startNaming(), f4: edit,
  backspace: () => (state.find || canBack() ? goBack() : up()), " ": togglePeek,
  escape: () => (state.find ? endFind() : choose([])),
};
const MOVES = new Set(["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End", "PageUp", "PageDown"]);
const REPEAT = new Set([...MOVES].filter((key) => key !== "Home" && key !== "End"));

/** Skróty, pod którymi przeglądarka ma coś swojego: odświeżenie strony, druk, własne szukanie. Działają na liście, w polach i nad podglądem,
    więc stoją przed wszystkim. W polach zostają tylko klawisze do pisania. */
const EDITING = new Set(["a", "c", "v", "x", "y", "z"]);
const BROWSER = new Set(["f1", "f7", "f11"]);
addEventListener("keydown", (event) => {
  if (event.altKey) return; // prawy Alt pisze litery, a Alt+F4 zamyka okno
  const { ctrlKey: ctrl, shiftKey: shift } = event;
  const low = event.key.toLowerCase();
  const find = low === "f3" || (ctrl && !shift && low === "f");
  if (find || low === "f5" || (ctrl && low === "r")) {
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat || isMenu() || isAsking()) return;
    if (!find) return void refresh();
    closePeek();
    $("search").focus();
    $("search").select();
  } else if (BROWSER.has(low) || (ctrl && low.length === 1 && !EDITING.has(low))) event.preventDefault();
}, { capture: true });

addEventListener("keydown", (event) => {
  const { key, shiftKey: shift } = event;
  const low = key.toLowerCase();
  // Prawy Alt to dla Windows Ctrl i Alt naraz, a po polsku pisze się nim litery.
  const [ctrl, alt] = [event.ctrlKey && !event.altKey, event.altKey && !event.ctrlKey];
  if (isMenu() || isAsking()) return;
  // Przytrzymany klawisz robi swoje raz. Inaczej Delete usuwałby plik za plikiem.
  if (event.repeat && !(REPEAT.has(key) && !alt) && !(key.length === 1 && key !== " " && !ctrl && !alt)) return event.preventDefault();
  if (isPeeking()) {
    if (key === "Escape" || (key === " " && !event.target.closest?.("button"))) closePeek();
    else if (key.startsWith("Arrow")) press(["list", "columns"].includes(mode()) ? { ArrowLeft: "ArrowUp", ArrowRight: "ArrowDown" }[key] ?? key : key, {});
    else return;
    return event.preventDefault();
  }
  const button = event.target.closest?.("button");
  const run = ctrl && shift ? { n: newFolder, c: () => paths().length && copyPath(paths()) }[low] : ctrl ? WITH_CTRL[low] : alt ? WITH_ALT[low] : button && (key === "Enter" || key === " ") ? null : ALONE[low];
  if (run) run();
  else if (key === "ContextMenu" || (shift && key === "F10")) {
    const node = state.cursor && active()?.pane.node(state.cursor);
    const box = (node ?? $("main")).getBoundingClientRect();
    menuAt(box.left + Math.min(40, box.width / 2), box.top + Math.min(40, box.height / 2));
  } else if (!alt && MOVES.has(key) && !button) press(key, { ctrl, shift });
  else if (!ctrl && !alt && key.length === 1 && key !== " ") type(key);
  else return;
  event.preventDefault();
});

// Boczne przyciski myszy: wstecz i dalej.
addEventListener("mouseup", (event) => {
  if (event.button !== 3 && event.button !== 4) return;
  event.preventDefault();
  if (isAsking()) return;
  if (event.button === 3) goBack();
  else next();
});
$("main").addEventListener("contextmenu", ({ clientX, clientY, target }) => target.closest(".view") && !target.closest(".heads") && menuAt(clientX, clientY));

/* ---- początek ---- */

onLook(({ explorer }) => {
  const look = explorer === "columns" ? "columns" : "tiles";
  if (state.look === look && root.dataset.explorer) return; // zmieniły się tylko kolory
  state.look = look;
  closeMenu();
  tell("look");
});

/** Okno było pod innymi, a pendrive'ów program nie pilnuje. */
addEventListener("focus", () => {
  if (!state.path) return;
  refresh();
  readPlaces();
  checkCut();
});

await listen("files-changed", ({ payload }) => {
  const seen = payload.paths.filter((path) => listing(path));
  if (seen.length) refresh(seen);
}, ours);
await listen("files-found", ({ payload }) => found(payload), ours);
await listen("files-go", ({ payload }) => {
  closePeek();
  giveUp();
  go(payload.path, { select: payload.select ? [payload.select] : null });
}, ours);
await listenDrops();
frame();
followWallpaper();
try {
  const start = await invoke("files_start");
  Object.assign(state.options, start.options);
  state.places = start.places;
  drawLook();
  const downloads = state.places.favorites.find((place) => place.id === "downloads");
  const left = sessionStorage.getItem("place"); // zmiana języka wczytuje stronę od nowa, a folder ma zostać ten sam
  addEventListener("pagehide", () => sessionStorage.setItem("place", state.path));
  await go(start.place ?? left ?? downloads?.path ?? COMPUTER, { select: start.select ? [start.select] : null });
} catch (reason) {
  say(said(reason), { wrong: true });
}
