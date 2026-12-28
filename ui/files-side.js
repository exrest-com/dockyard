/** Panel boczny okna „Pliki”: miejsca, dyski z zajętością i Kosz. Węzły powstają od nowa tylko wtedy, gdy przybyło albo ubyło miejsca,
    a liczby zmieniają się w tych samych: odświeżenie w środku kliknięcia nie może zabrać przycisku spod palca. */
import { el } from "./common.js";
import { locale, t } from "./words.js";
import { fillMeter, icon, meter, shapeOf } from "./files-art.js";
import { forShortcut, showMenu } from "./files-menu.js";
import { go, listing, refresh, setOptions, state } from "./files-state.js";
import { BIN, COMPUTER, letterOf, nameOf, roomOf, same, under } from "./files-words.js";

const panel = document.getElementById("places");
const digits = new Intl.NumberFormat(locale);
let drawn = "";

function place({ name, path }, shape, more = []) {
  const node = el("button", "place", { title: name, innerHTML: icon(shape) });
  node.append(el("span", "words", { textContent: name }), ...more);
  node.drop = () => path;
  node.path = path;
  node.addEventListener("click", () => {
    document.getElementById("search").value = "";
    if (same(path, state.path) && !state.find) return refresh();
    go(path, { root: path });
  });
  node.addEventListener("contextmenu", ({ clientX, clientY }) => showMenu(forShortcut({ name, path }), clientX, clientY));
  return node;
}

function drivePlace(drive) {
  const more = [meter(drive), el("small", "room"), el("small", "low", { textContent: t("Mało miejsca", "Low on space") })];
  if (letterOf(drive)) more.unshift(el("small", "letter", { textContent: letterOf(drive) }));
  const node = place(drive, shapeOf(drive), more);
  node.classList.add("drive");
  return node;
}

function fillDrive(node) {
  const drive = state.places.drives.find((each) => each.path === node.path);
  const { words, low, hint } = roomOf(drive);
  node.title = hint;
  node.classList.toggle("scarce", low);
  node.classList.toggle("silent", !drive.total);
  fillMeter(node.querySelector(".meter"), drive);
  node.querySelector(".room").textContent = words;
  node.querySelector(".low").hidden = !low;
}

/** Grupa z nagłówkiem, który ją zwija. Co jest zwinięte, pamiętają ustawienia. */
function group(id, name, list) {
  const node = el("section", "group", { id: `group-${id}`, ariaLabel: name });
  const head = el("button", "fold-up", { innerHTML: icon("next") });
  head.prepend(name);
  head.addEventListener("click", () => {
    const { folded } = state.options;
    setOptions({ folded: folded.includes(id) ? folded.filter((each) => each !== id) : [...folded, id] });
  });
  const title = el("h2", "");
  title.append(head);
  const inside = el("div", "inside");
  inside.append(...list);
  node.append(title, inside);
  node.group = id;
  return node;
}

function build() {
  const { favorites, drives } = state.places;
  const tiles = state.look === "tiles";
  const count = el("small", "count");
  const bin = place({ name: nameOf(BIN), path: BIN }, "bin", [count]);
  const end = el("section", "group last", { ariaLabel: nameOf(BIN) });
  end.append(bin);
  panel.replaceChildren(
    group("places", tiles ? t("Miejsca", "Places") : t("Ulubione", "Favourites"), favorites.map((each) => place(each, each.id))),
    group("drives", t("Dyski", "Drives"), drives.map(drivePlace)),
    tiles ? end : group("other", t("Inne", "Other"), [place({ name: nameOf(COMPUTER), path: COMPUTER }, "computer"), bin]),
  );
}

/** Uzgadnia panel ze stanem. */
export function drawSidebar() {
  const { favorites, drives } = state.places;
  const now = JSON.stringify([state.look, favorites, drives.map(({ path, name, kind, portable }) => [path, name, kind, portable])]);
  if (now !== drawn) build();
  drawn = now;
  for (const node of panel.querySelectorAll(".drive")) fillDrive(node);
  for (const node of panel.querySelectorAll(".group")) {
    if (!node.group) continue;
    const folded = state.options.folded.includes(node.group);
    node.querySelector(".inside").hidden = folded;
    node.querySelector(".fold-up").ariaExpanded = String(!folded);
  }
  drawCount();
  markPlace();
}

/** Ile rzeczy jest w Koszu. Otwarty mówi to sam, a poza nim liczba jest tylko wtedy, gdy program i tak ją zna. */
function drawCount() {
  const node = panel.querySelector(".count");
  const many = (state.path === BIN ? listing()?.entries.length : null) ?? state.places.binned;
  node.hidden = !many;
  node.textContent = many ? digits.format(many) : "";
  node.title = t(`Rzeczy w Koszu: ${node.textContent}`, `Items in the Recycle Bin: ${node.textContent}`);
}

/** Podświetla miejsce, w którym leży otwarty folder, a gdy jego grupa jest zwinięta, jej nagłówek. */
function markPlace() {
  const list = [...panel.querySelectorAll(".place")];
  const near = list.filter((node) => state.path && under(node.path, state.path)).sort((a, b) => b.path.length - a.path.length)[0];
  for (const node of list) node.ariaCurrent = String(node === near);
  for (const node of panel.querySelectorAll(".group")) node.classList.toggle("here", node.contains(near ?? null) && node.querySelector(".inside")?.hidden === true);
}
