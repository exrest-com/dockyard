/** Poświata u góry ekranu. Kiedy i jak ma świecić, mówi wyspa (`aura` w src/island.rs). */
import { aurora, loud } from "./agent.js";
import { invoke, listen } from "./common.js";

const FADE = 650; // ms; trochę dłużej niż gaśnięcie w agent.css
const glow = aurora();
document.body.append(glow);
let leaving = 0;

await listen("aura", ({ payload: mood }) => {
  clearTimeout(leaving);
  loud(glow, 0);
  document.documentElement.classList.remove("asleep");
  document.body.classList.toggle("lit", Boolean(mood));
  if (mood) return document.body.classList.toggle("work", mood === "work");
  leaving = setTimeout(() => {
    document.documentElement.classList.add("asleep");
    invoke("aura_over");
  }, FADE);
});
invoke("aura_ready"); // zapalono ją, zanim strona się wczytała
listen("agent", ({ payload: { kind, level } }) => kind === "level" && loud(glow, level));
