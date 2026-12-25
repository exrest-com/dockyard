/** Wyszukiwarka: samo pole nad paskiem, a wyniki wyrastają z niego w górę. */
import { invoke, onOpen } from "./common.js";
import { follow, loadApps } from "./find.js";
import { control, createList } from "./list.js";

const $ = (id) => document.getElementById(id);
const [search, results, content] = ["search", "results", "content"].map($);
const list = createList(content);

/** Panel rośnie i maleje razem z treścią, zamiast skakać. */
function fit() {
  content.style.height = "auto";
  const height = content.scrollHeight + 2;
  content.style.height = "";
  results.style.height = `${height}px`;
}

follow(search, (query, groups, fresh) => {
  $("hint").hidden = !query;
  if (!query) {
    results.style.height = "0px";
    results.hidden = true;
    return list.show([]);
  }
  if (fresh) list.forget();
  if (results.hidden) {
    results.hidden = false;
    results.getBoundingClientRect(); // żeby pierwsze otwarcie też rosło od zera
  }
  // Najlepsze trafienie na samym dole, tuż nad polem, a im wyżej, tym dalsze.
  const upward = (title, some) => list.section(title, "rows", [...some].reverse());
  list.show([
    ...upward("Więcej", groups.more),
    ...upward("Pliki i foldery", groups.files.slice(0, groups.apps.length ? 4 : 8)),
    ...upward("Ustawienia", groups.pages),
    ...upward("Aplikacje", groups.apps),
    ...upward("Wynik", groups.sums),
  ], (all) => all.at(-1));
  fit();
  content.scrollTop = content.scrollHeight;
});
control(search, list);

// Okno jest większe niż to, co widać, więc kliknięcie obok ma działać jak kliknięcie poza nim.
addEventListener("pointerdown", ({ target }) => {
  if (!target.closest(".glass")) invoke("close_popup");
});

onOpen(() => {
  search.value = "";
  search.dispatchEvent(new Event("input"));
  search.focus();
  loadApps();
});
loadApps();
