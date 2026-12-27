/** Szukanie miejscowości. Tak samo działa w okienku pogody i w Centrum, a każde ma własny wygląd. */
import { el, invoke } from "./common.js";
import { t } from "./words.js";

/** `say(text, blocked)` mówi, co się dzieje; `blocked`, gdy pomóc mogą ustawienia lokalizacji. `saved` woła się po zapisaniu miejsca. */
export function createFinder({ form, input, here, places, say, saved }) {
  let asked = 0;
  let choice = 0; // ostatni wybór miejsca unieważnia wcześniejsze
  let timer = 0;

  async function find() {
    const query = input.value.trim();
    const turn = ++asked;
    if (query.length < 2) return places.replaceChildren();
    try {
      const found = await invoke("find_place", { query });
      if (turn !== asked) return; // w międzyczasie wpisano coś innego
      say(found.length ? "" : t(`Nie znam miejscowości „${query}”.`, `I do not know a place called “${query}”.`));
      places.replaceChildren(...found.map((place) => {
        const button = el("button", "", { type: "button" });
        button.append(place.name, el("small", "", { textContent: place.region }));
        button.addEventListener("click", () => choose(place));
        return button;
      }));
    } catch (reason) {
      if (turn === asked) say(String(reason));
    }
  }

  async function choose(place) {
    choice += 1;
    try {
      await invoke("set_place", { place });
      await saved();
    } catch (reason) {
      say(String(reason));
    }
  }

  here.addEventListener("click", async () => {
    const turn = ++choice;
    say(t("Ustalam położenie…", "Finding your location…"));
    try {
      const place = await invoke("my_location");
      if (turn === choice) await choose(place);
    } catch (reason) {
      if (turn === choice) say(String(reason), true);
    }
  });
  input.addEventListener("input", () => {
    clearTimeout(timer);
    asked += 1; // Enter nie może wybrać wyniku dla poprzedniego tekstu
    places.replaceChildren();
    timer = setTimeout(find, 250);
  });
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    places.firstElementChild?.click();
  });

  /** Od nowa: spóźnione odpowiedzi na to, o co pytano wcześniej, już się nie liczą. */
  return () => {
    clearTimeout(timer);
    asked += 1;
    choice += 1;
    input.value = "";
    places.replaceChildren();
  };
}
