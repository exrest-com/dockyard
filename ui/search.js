/** Wyszukiwarka: samo pole przy pasku, a wyniki wyrastają z niego w górę albo, gdy pasek jest u góry, w dół. */
import { invoke, onOpen } from "./common.js";
import { follow, loadApps } from "./find.js";
import { control, createList } from "./list.js";
import { t } from "./words.js";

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
  // Najlepsze trafienie leży tuż przy polu, a im dalej od niego, tym słabsze.
  const down = document.documentElement.dataset.edge === "top";
  const away = (all) => (down ? all : [...all].reverse());
  const sections = away([
    [t("Wynik", "Result"), groups.sums],
    [t("Aplikacje", "Apps"), groups.apps],
    [t("Ustawienia", "Settings"), groups.pages],
    [t("Pliki i foldery", "Files and folders"), groups.files.slice(0, groups.apps.length ? 4 : 8)],
    [t("Więcej", "More"), groups.more],
  ]);
  list.show(sections.flatMap(([title, some]) => list.section(title, "rows", away(some))), (all) => all.at(down ? 0 : -1));
  fit();
  content.scrollTop = down ? 0 : content.scrollHeight;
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
