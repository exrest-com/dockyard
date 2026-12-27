/** Dzwonek na pasku. Zna same liczby: treści powiadomień pasek nie dostaje. */
import { el, invoke, listen } from "./common.js";
import { BELL, short, summary } from "./notices-words.js";

export async function createBell(button) {
  button.innerHTML = `<svg viewBox="0 0 20 20" aria-hidden="true">${BELL}</svg>`;
  const badge = el("i", "", { ariaHidden: "true" });
  button.append(badge);
  let before = null;
  function show(sign) {
    button.title = button.ariaLabel = summary(sign);
    button.classList.toggle("fresh", sign.fresh > 0);
    button.classList.toggle("number", sign.number);
    if (sign.fresh) badge.textContent = sign.number ? short(sign.fresh) : ""; // gasnący znaczek nie zmienia się po drodze
    if (before && sign.fresh > before.fresh) {
      button.classList.remove("rings");
      button.offsetWidth; // dzwoni od nowa także wtedy, gdy poprzednie dzwonienie jeszcze trwa
      button.classList.add("rings");
    }
    before = sign;
  }
  button.addEventListener("animationend", ({ animationName }) => animationName === "bell-rings" && button.classList.remove("rings"));
  let told = false; // zdarzenie jest nowsze od pierwszego odczytu
  await listen("notices-sign", ({ payload }) => {
    told = true;
    show(payload);
  });
  const first = await invoke("notices_sign");
  if (!told && first) show(first);
}
