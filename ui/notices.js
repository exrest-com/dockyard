/** Okienko z powiadomieniami Windows, zebranymi po programach. Treść jest cudza, więc trafia na stronę tylko przez `textContent`. */
import { el, iconFor, invoke, label, listen, onOpen } from "./common.js";
import { gear } from "./gear.js";
import { BELL, exact, moment, more } from "./notices-words.js";
import { t } from "./words.js";

const $ = (id) => document.getElementById(id);
const list = $("list");
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const EASE = "cubic-bezier(.22, 1, .36, 1)";
const CROSS = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="m6 6 8 8M14 6l-8 8"/></svg>';
const ARROW = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="m5.500 8 4.500 4.500L14.500 8"/></svg>';
/** Odpowiedź wysłana tuż przed usunięciem ma jeszcze to, czego już nie ma. */
const LATE = 1500;

$("sign").innerHTML = `<svg viewBox="0 0 20 20" aria-hidden="true">${BELL}</svg>`;

let view = null;
let open = false;
const groups = new Map(); // program → { node, cards, notes, more, wide }
const gone = new Map(); // numer → kiedy usunięty

/* ---- ruch ---- */

function enter(node) {
  if (!open || calm.matches) return;
  const height = node.offsetHeight;
  node.animate([{ height: 0, opacity: 0, transform: "translateY(-6px) scale(.98)", overflow: "hidden" }, { height: `${height}px`, opacity: 1, transform: "none", overflow: "hidden" }], { duration: 260, easing: EASE });
}

/** `away`: wpis zniknął naprawdę, więc odjeżdża w bok, a nie tylko się zwija. */
function leave(node, away, wait = 0) {
  node.classList.add("leaving");
  node.inert = true;
  if (!open || calm.matches) return node.remove();
  const { height, marginBottom } = getComputedStyle(node);
  const slide = away ? [{ opacity: 1, transform: "none" }, { opacity: 0, transform: "translateX(36px)" }] : [{ opacity: 1 }, { opacity: 0 }];
  node.animate(slide, { duration: away ? 170 : 130, delay: wait, easing: "ease-in", fill: "both" });
  node.animate([{ height, marginBottom, overflow: "hidden" }, { height: 0, marginBottom: 0, overflow: "hidden" }], { duration: 230, delay: wait + (away ? 110 : 0), easing: EASE, fill: "both" }).finished.then(() => node.remove(), () => node.remove());
}

/* ---- wpis ---- */

function makeNote(group, note) {
  const node = el("article", "note", { tabIndex: 0 });
  node.innerHTML = `<header><b dir="auto"></b><time></time></header><p dir="auto"></p><button class="fold" tabindex="-1">${ARROW}</button><button class="cross" title="${t("Usuń", "Remove")}" aria-label="${t("Usuń powiadomienie", "Remove the notification")}">${CROSS}</button>`;
  node.dataset.id = note.id;
  const [head, text, fold, cross] = node.children;
  head.firstChild.textContent = note.title || t("Powiadomienie bez treści", "Notification without text");
  text.textContent = note.text;
  text.hidden = !note.text;
  head.lastChild.title = exact(note.when);
  fold.addEventListener("click", (event) => {
    event.stopPropagation();
    unfold(node);
  });
  cross.addEventListener("click", (event) => {
    event.stopPropagation();
    remove([note.id], event.detail === 0 && node); // z klawiatury skupienie idzie dalej, a nie znika
  });
  node.addEventListener("click", () => getSelection().isCollapsed && launch(group));
  return node;
}

/** Strzałka jest tylko tam, gdzie coś się nie mieści. */
function measure(node) {
  const [, text, fold] = node.children;
  if (node.classList.contains("whole")) return;
  fold.hidden = text.hidden || text.scrollHeight <= text.clientHeight + 1;
  if (!fold.hidden) name(fold, false);
}

function name(fold, whole) {
  fold.title = fold.ariaLabel = whole ? t("Zwiń", "Show less") : t("Pokaż całość", "Show all of it");
  fold.ariaExpanded = whole;
}

function unfold(node, whole = !node.classList.contains("whole")) {
  const [, text, fold] = node.children;
  if (fold.hidden || whole === node.classList.contains("whole")) return;
  const before = text.offsetHeight;
  node.classList.toggle("whole", whole);
  name(fold, whole);
  if (!calm.matches) text.animate([{ height: `${before}px` }, { height: `${text.offsetHeight}px` }], { duration: 240, easing: EASE });
}

const launch = (id) => view.groups.find((group) => group.id === id)?.target && invoke("notices_open", { group: id });

/* ---- grupa ---- */

function makeGroup({ id, name: called, target }) {
  const node = el("section", "group");
  node.innerHTML = `<header><h2 dir="auto"></h2><button class="cross">${CROSS}</button></header><div class="cards"></div><button class="more"><span></span>${ARROW}</button>`;
  const [head, cards, button] = node.children;
  const known = called || t("Nieznany program", "Unknown app");
  const icon = target ? iconFor({ target, name: known }) : el("span", "icon letter", { textContent: known.trim().charAt(0).toUpperCase() });
  head.prepend(icon);
  head.querySelector("h2").textContent = node.ariaLabel = known;
  const cross = head.lastElementChild;
  cross.title = cross.ariaLabel = t(`Wyczyść: ${known}`, `Clear: ${known}`);
  const box = { node, cards, button, notes: new Map(), wide: false };
  cross.addEventListener("click", () => remove(view.groups.find((group) => group.id === id).notes.map((note) => note.id)));
  button.addEventListener("click", () => spread(id));
  node.classList.toggle("opens", Boolean(target));
  return box;
}

function spread(id, wide = !groups.get(id).wide) {
  groups.get(id).wide = wide;
  draw();
}

/** Uzgadnia węzły z listą; odjeżdżające zostają na swoich miejscach, dopóki nie znikną. */
function settle(parent, wanted) {
  let at = parent.firstElementChild;
  for (const node of wanted) {
    while (at?.classList.contains("leaving")) at = at.nextElementSibling;
    if (at === node) at = at.nextElementSibling;
    else if (parent.moveBefore && node.isConnected) parent.moveBefore(node, at); // nie gubi skupienia ani ruchu
    else parent.insertBefore(node, at);
  }
}

function drawGroup(group, now) {
  if (!groups.has(group.id)) groups.set(group.id, makeGroup(group));
  const box = groups.get(group.id);
  const { cards, notes, button } = box;
  const rest = group.notes.length - 1;
  box.wide &&= rest > 0;
  const seen = box.wide ? group.notes : group.notes.slice(0, 1);
  const [all, visible] = [new Set(group.notes.map(({ id }) => id)), new Set(seen.map(({ id }) => id))];
  let late = 0;
  for (const [id, node] of notes) {
    if (visible.has(id)) continue;
    notes.delete(id);
    leave(node, !all.has(id), Math.min(late++, 6) * 22);
  }
  const fresh = [];
  for (const note of seen) {
    if (!notes.has(note.id)) {
      notes.set(note.id, makeNote(group.id, note));
      fresh.push(notes.get(note.id));
    }
    const node = notes.get(note.id);
    node.classList.toggle("fresh", note.fresh);
    node.querySelector("time").textContent = moment(note.when, now);
  }
  settle(cards, seen.map(({ id }) => notes.get(id)));
  button.hidden = !rest;
  button.classList.toggle("wide", box.wide);
  button.ariaExpanded = box.wide;
  button.firstChild.textContent = box.wide ? t("Pokaż mniej", "Show less") : more(rest);
  return fresh;
}

/* ---- całość ---- */

/** Co powiedzieć, gdy nie ma listy: nagłówek, zdanie i główny guzik. */
function state() {
  if (view.access === "denied") {
    return [t("Windows nie pozwala czytać powiadomień", "Windows does not allow reading notifications"), t("Włącz „Dostęp do powiadomień” w ustawieniach prywatności, a pojawią się tutaj.", "Turn on “Notification access” in the privacy settings and they will appear here."), t("Otwórz ustawienia Windows", "Open Windows settings"), () => invoke("open_from_popup", { target: "ms-settings:privacy-notifications" })];
  }
  if (view.access === "unasked") {
    return [t("Potrzebna jest zgoda Windows", "Windows needs your permission"), t("Bez niej Dockyard nie widzi powiadomień. Zostają na tym komputerze i nigdzie się nie zapisują.", "Without it Dockyard cannot see notifications. They stay on this computer and are not saved anywhere."), t("Zezwól", "Allow"), () => invoke("notices_allow")];
  }
  if (view.trouble) return [t("Windows nie odpowiada", "Windows is not answering"), t("Nie udało się odczytać powiadomień.", "Notifications could not be read."), t("Spróbuj ponownie", "Try again"), () => invoke("notices_check")];
  if (view.access === "unknown") return [t("Sprawdzam…", "Checking…"), ""];
  return [t("Nie ma nowych powiadomień", "No new notifications"), ""];
}

let act = null; // co robi główny guzik
let groupsWere = 0;
function draw() {
  if (!view) return;
  const now = new Date();
  const some = view.groups.length > 0;
  $("count").hidden = $("clear").hidden = !some;
  $("count").textContent = view.total;
  $("stale").hidden = !(some && view.trouble);
  const extra = view.total - view.groups.reduce((all, { notes }) => all + notes.length, 0);
  $("rest").hidden = extra <= 0;
  $("rest").textContent = t(`Widać najnowsze. Starszych jest jeszcze ${extra}.`, `These are the newest ones. There are ${extra} older.`);

  if (some) list.hidden = false;
  const wanted = new Set(view.groups.map(({ id }) => id));
  let late = 0;
  for (const [id, { node }] of groups) {
    if (wanted.has(id)) continue;
    groups.delete(id);
    leave(node, true, Math.min(late++, 6) * 35);
  }
  const added = [];
  for (const group of view.groups) {
    const known = groups.has(group.id);
    const fresh = drawGroup(group, now);
    added.push(...(known ? fresh : [groups.get(group.id).node]));
  }
  settle(list, view.groups.map(({ id }) => groups.get(id).node));
  for (const node of list.querySelectorAll(".note:not(.leaving)")) measure(node);
  added.forEach(enter);

  // Pusta lista pokazuje się dopiero wtedy, gdy ostatni wpis odjedzie.
  const empty = () => {
    if (view.groups.length) return;
    list.hidden = true;
    const [title, text, button, press] = state();
    const box = $("state");
    const first = box.hidden;
    box.hidden = false;
    box.dataset.kind = view.access === "allowed" ? (view.trouble ? "trouble" : "empty") : view.access;
    box.querySelector("b").textContent = title;
    box.querySelector("p").textContent = text;
    $("main").hidden = !button;
    $("main").textContent = button ?? "";
    $("native").hidden = !button;
    act = press;
    if (first && groupsWere && open && !calm.matches) box.animate([{ opacity: 0, transform: "translateY(6px)" }, { opacity: 1, transform: "none" }], { duration: 260, easing: EASE });
  };
  if (some) $("state").hidden = true;
  else if (list.querySelector(".leaving")) setTimeout(empty, 360 + late * 35);
  else empty();
  if (some) groupsWere = view.groups.length;
}

/** Po usunięciu z klawiatury skupienie przechodzi na wpis, który wszedł na to miejsce, albo na sąsiada. */
function remove(ids, from = null, all = false) {
  const next = from && (neighbour(from, 1, ids) ?? neighbour(from, -1, ids));
  const box = from && [...groups.values()].find(({ node }) => node.contains(from));
  for (const id of ids) gone.set(id, Date.now());
  take(all ? { ...view, total: ids.length } : view); // razem ze starszymi, których tu nie widać
  if (all) invoke("notices_clear", { ids });
  else invoke("notices_remove", { ids });
  const heir = box && !box.wide && [...groups.values()].includes(box) ? box.cards.querySelector(".note:not(.leaving)") : next;
  heir?.focus();
}

/** Nowa lista bez tego, co człowiek właśnie usunął. */
function take(next) {
  for (const [id, since] of gone) if (Date.now() - since > LATE) gone.delete(id);
  const left = next.groups.map((group) => ({ ...group, notes: group.notes.filter(({ id }) => !gone.has(id)) }));
  const lost = next.groups.reduce((all, { notes }, index) => all + notes.length - left[index].notes.length, 0);
  view = { ...next, total: next.total - lost, groups: left.filter(({ notes }) => notes.length) };
  draw();
}

$("clear").addEventListener("click", () => remove(view.groups.flatMap(({ notes }) => notes.map(({ id }) => id)), null, true));
$("main").addEventListener("click", () => act?.());
$("native").addEventListener("click", () => {
  invoke("close_popup");
  invoke("system", { action: "notifications" });
});
gear($("setup"), "notices");

/* ---- klawiatura ---- */

const stops = () => [...list.querySelectorAll(".note:not(.leaving), .more:not([hidden])")].filter((node) => !node.closest(".leaving"));
function neighbour(from, step, without = []) {
  const all = stops();
  let at = all.indexOf(from) + step;
  while (all[at] && without.includes(Number(all[at].dataset.id))) at += step;
  return all[at] ?? null;
}

addEventListener("keydown", (event) => {
  const { key } = event;
  if (key === "Escape") return invoke("close_popup");
  const here = document.activeElement?.closest?.(".note, .more");
  const step = { ArrowDown: 1, ArrowUp: -1 }[key];
  if (step) {
    const next = here ? neighbour(here, step) : stops().at(step > 0 ? 0 : -1);
    next?.focus();
    next?.scrollIntoView({ block: "nearest" });
    return event.preventDefault();
  }
  if (key === "Home" || key === "End") return stops().at(key === "Home" ? 0 : -1)?.focus();
  if (!here) return;
  if (key === "ArrowRight" || key === "ArrowLeft") {
    if (here.matches(".note")) unfold(here, key === "ArrowRight");
    else here.click();
    return event.preventDefault();
  }
  if (!here.matches(".note")) return;
  if (key === "Delete") remove([Number(here.dataset.id)], here);
  if (key === "Enter" && document.activeElement === here) here.click();
});

/* ---- okno ---- */

/** Program przycina okno do karty, żeby puste miejsce nad nią przepuszczało kliknięcia. */
let settled = 0;
function fit() {
  if (!settled) invoke("quick_fit", { height: null });
  clearTimeout(settled);
  settled = setTimeout(() => {
    settled = 0;
    invoke("quick_fit", { height: document.body.offsetHeight });
  }, 120);
}
new ResizeObserver(() => {
  for (const node of list.querySelectorAll(".note:not(.leaving)")) measure(node); // od szerokości zależy, co się mieści
  fit();
}).observe(document.body);

let told = false; // zdarzenie jest nowsze od pierwszego odczytu
await listen("notices", ({ payload }) => {
  told = true;
  take(payload);
});
const first = await invoke("notices_state");
if (!told && first) take(first);

let timer = 0; // „12 min temu” się starzeje, ale tylko wtedy, gdy ktoś patrzy
await listen("close", () => {
  open = false;
  clearInterval(timer);
}, { target: { kind: "AnyLabel", label } });
onOpen(() => {
  clearTimeout(settled);
  settled = 0;
  fit();
  for (const box of groups.values()) box.wide = false; // każde otwarcie zaczyna od przeglądu
  for (const node of list.querySelectorAll(".whole")) node.classList.remove("whole");
  draw();
  list.scrollTop = 0;
  open = true;
  clearInterval(timer);
  timer = setInterval(draw, 20_000);
  invoke("notices_check");
});
