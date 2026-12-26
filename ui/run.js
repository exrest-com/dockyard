/** Jedna praca asystenta w rozmowie: „Myślę”, potem kroki jeden pod drugim, na końcu zwinięte podsumowanie. */
import { el } from "./common.js";
import { chevron, glyph, halted, orb, rays, roll, seconds, short, steps, tick } from "./agent.js";
import { t } from "./words.js";

/** `label` to napis w trakcie pracy; `past` oznacza pracę wczytaną z historii, bez zegara. */
export function createRun({ label = t("Pracuję", "Working"), past = false } = {}) {
  const node = el("div", "run working thinking");
  const head = el("button", "head", { type: "button", ariaExpanded: "true" });
  const title = el("b", "roll shimmer");
  const time = el("span", "time");
  const fold = el("div", "fold");
  const list = el("ol", "");
  head.append(rays(), orb(), tick(), halted(), title, time, chevron());
  fold.append(list);
  node.append(head, fold);
  roll(title, t("Myślę", "Thinking"));

  const since = performance.now();
  let count = 0;
  let row = null; // wiersz tego, co dzieje się teraz
  const timer = past ? 0 : setInterval(() => (time.textContent = seconds(Math.round((performance.now() - since) / 1000) * 1000)), 1000);

  const open = (on) => {
    head.ariaExpanded = String(on);
    node.classList.toggle("folded", !on);
    list.inert = !on;
  };
  head.addEventListener("click", () => count && open(node.classList.contains("folded")));

  function addRow() {
    row?.classList.remove("now");
    row = el("li", "now");
    row.append(el("span", "node"), el("span", "roll shimmer"));
    list.append(row);
  }
  const say = (drawing, text) => {
    row.firstChild.replaceChildren(...drawing);
    roll(row.lastChild, text);
  };

  return {
    node,
    step(text) {
      node.hidden = false;
      if (!count++) {
        node.classList.remove("thinking");
        roll(title, label);
      }
      if (row?.dataset.idle) delete row.dataset.idle; // „Myślę” zamienia się w krok, który z tego wyszedł
      else addRow();
      row.title = text;
      say([glyph(text)], short(text));
    },
    /** Krok się skończył, a model decyduje, co dalej (albo pisze odpowiedź). */
    think(text = t("Myślę", "Thinking")) {
      node.hidden = false;
      if (!count) return roll(title, text);
      if (!row.dataset.idle) addRow();
      row.dataset.idle = "true";
      say([el("i", "beat")], text);
    },
    /** Odpowiedź już się pisze, więc samo „Myślę” nie ma czego dodać. */
    write() {
      if (count) this.think(t("Piszę odpowiedź", "Writing the answer"));
      else node.hidden = true;
    },
    end(text = steps(count), broken = false) {
      clearInterval(timer);
      if (!count) return node.remove();
      if (row.dataset.idle) row.remove();
      row.classList.remove("now");
      node.classList.remove("working");
      node.classList.add("over");
      node.classList.toggle("broken", broken);
      time.textContent = "";
      title.classList.remove("shimmer"); // brak ruchu znaczy, że to już na pewno koniec
      roll(title, text);
      if (past) open(false);
      else setTimeout(() => node.matches(":hover") || open(false), 900);
    },
  };
}
