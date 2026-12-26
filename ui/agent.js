/** Wspólny wygląd pracy asystenta: kula, promienie, znaczki kroków i przewijany napis. */
import { el } from "./common.js";
import { locale, plural } from "./words.js";

const EASE = "cubic-bezier(.22, 1, .36, 1)";
const calm = matchMedia("(prefers-reduced-motion: reduce)");

const cells = (className, count) => {
  const box = el("span", className, { ariaHidden: "true" });
  box.append(...Array.from({ length: count }, () => el("i", "")));
  return box;
};
/** Znak asystenta: kula, w której kręci się światło, gdy przodek ma klasę `working`. */
export const orb = () => cells("orb", 1);
/** Kolorowa poświata przy krawędzi; świeci, gdy przodek ma klasę `lit`. */
export function aurora() {
  const box = el("div", "aurora", { ariaHidden: "true" });
  box.append(cells("", 3));
  return box;
}
/** Jak głośno ktoś mówi (0–1); ruchem zajmuje się arkusz stylów. */
export const loud = (node, level) => node.style.setProperty("--level", level.toFixed(2));
/** Osiem promieni gasnących jeden po drugim: asystent się namyśla. */
export const rays = () => cells("rays", 8);

export function drawing(path, className = "") {
  const box = el("span", `drawing ${className}`, { ariaHidden: "true" });
  box.innerHTML = `<svg viewBox="0 0 20 20">${path}</svg>`;
  return box;
}
export const tick = () => drawing('<path pathLength="1" d="m4.5 10.5 3.6 3.6 7.4-8"/>', "tick");
export const halted = () => drawing('<rect x="6" y="6" width="8" height="8" rx="2" fill="currentColor" stroke="none"/>', "halted");
export const chevron = () => drawing('<path d="m6 8 4 4 4-4"/>', "chevron");

/** Znaczek kroku poznajemy po czasowniku, od którego silnik zaczyna każdy opis. Angielskie czasowniki bez tłumaczenia: tak zaczynają się opisy po angielsku. */
const kinds = [
  [/^(Klikam|Najeżdżam|Wybieram|Przeciągam|Clicking|Double-clicking|Right-clicking|Hovering|Choosing|Dragging)/, '<path d="m5 4 10.5 5.2-4.6 1.5-1.8 4.6Z"/>'], // bez tłumaczenia
  [/^(Piszę|Wypełniam|Naciskam|Typing|Filling|Pressing)/, '<rect x="2.8" y="5.5" width="14.4" height="9" rx="2.2"/><path d="M6 8.5h.01M10 8.5h.01M14 8.5h.01M7.2 11.6h5.6"/>'], // bez tłumaczenia
  [/^(Czytam|Sprawdzam|Robię zrzut|Reading|Checking|Taking a screenshot)/, '<path d="M2.8 10S5.4 5.2 10 5.2 17.2 10 17.2 10 14.6 14.8 10 14.8 2.8 10 2.8 10Z"/><circle cx="10" cy="10" r="2.2"/>'], // bez tłumaczenia
  [/^(Otwieram|Przełączam|Opening|Switching)/, '<path d="M8.5 4.5H6a2 2 0 0 0-2 2V14a2 2 0 0 0 2 2h7.5a2 2 0 0 0 2-2v-2.5M11.5 4H16v4.5M15.6 4.4 9.5 10.5"/>'], // bez tłumaczenia
  [/^(Czekam|Waiting)/, '<circle cx="10" cy="10" r="6.4"/><path d="M10 6.4V10l2.4 1.6"/>'], // bez tłumaczenia
  [/^(Przewijam|Scrolling)/, '<path d="M10 4v12M6.5 7 10 3.8 13.5 7M6.5 13l3.5 3.2 3.5-3.2"/>'], // bez tłumaczenia
];
const other = '<path d="m10 3.6 1.7 4.7 4.7 1.7-4.7 1.7L10 16.4l-1.7-4.7L3.6 10l4.7-1.7Z"/>';
export const glyph = (step) => drawing(kinds.find(([verb]) => verb.test(step))?.[1] ?? other);

/** Z adresu strony zostaje sama nazwa, bo reszta i tak się nie mieści. */
export const short = (step) => step.replace(/https?:\/\/(?:www\.)?([^/?#”]+)[^”]*/, "$1");

/** Zmienia napis: stary rozmywa się do góry, nowy wjeżdża od dołu. */
export function roll(node, text) {
  if (node.dataset.text === text) return;
  node.dataset.text = text;
  const old = node.querySelectorAll(":scope > :not(.gone)");
  const next = el("span", "", { textContent: text });
  node.append(next);
  if (calm.matches || !old.length) return old.forEach((span) => span.remove());
  for (const span of old) {
    span.classList.add("gone");
    span.ariaHidden = "true";
    const out = span.animate([{}, { opacity: 0, filter: "blur(4px)", transform: "translateY(-65%)" }], { duration: 200, easing: EASE });
    out.onfinish = () => span.remove();
  }
  next.animate([{ opacity: 0, filter: "blur(4px)", transform: "translateY(65%)" }, {}], { duration: 320, easing: EASE });
}

export const steps = (count) => `${count} ${plural(count, ["krok", "kroki", "kroków"], ["step", "steps"])}`;
const number = new Intl.NumberFormat(locale, { maximumFractionDigits: 1 });
export const seconds = (ms) => `${number.format(ms < 10_000 ? ms / 1000 : Math.round(ms / 1000))} s`;
export const clock = (ms) => `${Math.floor(ms / 60_000)}:${String(Math.floor(ms / 1000) % 60).padStart(2, "0")}`;
