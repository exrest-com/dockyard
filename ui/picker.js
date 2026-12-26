import { el, iconFor, invoke, listen, onOpen } from "./common.js";
import { byName, plain } from "./match.js";
import { t } from "./words.js";

const search = document.getElementById("search");
const list = document.getElementById("apps");
const note = document.getElementById("note");
let rows = []; // { node, key, item }
let current = null;

// Ikony wczytujemy dopiero, gdy wiersz pojawi się na ekranie.
const lazy = new IntersectionObserver((entries) => {
  for (const { isIntersecting, target: node } of entries) {
    if (!isIntersecting) continue;
    lazy.unobserve(node);
    node.firstChild.replaceWith(iconFor(rows.find((row) => row.node === node).item));
  }
}, { root: list, rootMargin: "200px" });

function setCurrent(row, scroll = false) {
  current?.node.classList.remove("current");
  current = row ?? null;
  current?.node.classList.add("current");
  if (scroll) current?.node.scrollIntoView({ block: "nearest" });
}

function createRow(item, index) {
  const node = el("button", "row", { id: `app-${index}`, tabIndex: -1, role: "option" });
  node.append(el("span", "icon"), el("span", "name", { textContent: item.name }), el("span", "state"));
  const row = { node, item, key: plain(item.name) };
  node.addEventListener("click", () => toggle(row));
  node.addEventListener("pointermove", () => setCurrent(row));
  return row;
}

async function toggle({ item }) {
  try {
    await invoke("toggle_app", { item });
  } catch (reason) {
    showNote(String(reason));
  }
  search.focus();
}

function markPinned(items) {
  const pinned = new Set(items.map((item) => item.target));
  for (const { node, item } of rows) {
    const on = pinned.has(item.target);
    node.ariaSelected = String(on);
    node.lastChild.textContent = on ? t("Na półce", "On the shelf") : t("Dodaj", "Add");
  }
}

function showNote(text) {
  note.textContent = text;
  note.hidden = !text;
  list.hidden = Boolean(text);
}

const visible = () => rows.filter((row) => !row.node.hidden);

function filter() {
  const words = plain(search.value).split(/\s+/).filter(Boolean);
  for (const row of rows) row.node.hidden = !words.every((word) => row.key.includes(word));
  const found = visible();
  showNote(found.length ? "" : t(`Nic nie pasuje do „${search.value.trim()}”.`, `Nothing matches “${search.value.trim()}”.`));
  list.scrollTop = 0;
  setCurrent(found[0]);
}

search.addEventListener("input", filter);
addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    invoke("close_popup");
  } else if (event.key === "Enter" && current) {
    toggle(current);
  } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    const found = visible();
    const next = found.indexOf(current) + (event.key === "ArrowDown" ? 1 : -1);
    setCurrent(found[Math.min(Math.max(next, 0), found.length - 1)], true);
  }
});

await listen("items", ({ payload }) => markPinned(payload));
onOpen(() => {
  search.value = "";
  if (rows.length) filter();
  search.focus();
});
try {
  const [apps, pinned] = await Promise.all([invoke("list_apps"), invoke("items")]);
  apps.sort(byName);
  rows = apps.map(createRow);
  list.append(...rows.map((row) => row.node));
  markPinned(pinned);
  filter();
  rows.forEach((row) => lazy.observe(row.node));
} catch (reason) {
  showNote(t(`Nie udało się wczytać listy aplikacji: ${reason}`, `Could not load the list of apps: ${reason}`));
}
