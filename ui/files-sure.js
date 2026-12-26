/** Pytanie przed czymś, czego nie da się cofnąć. Klawiatura zaczyna na „Anuluj”, a Escape i klik obok znaczą „nie”. */
import { el } from "./common.js";
import { t } from "./words.js";

const box = document.getElementById("sure");
/** Tyle trzeba na przeczytanie. Pytanie otwiera się pod wskaźnikiem, więc drugi klik dwukliku w menu trafiłby od razu w „tak”. */
const READ = 700;
let since = 0;
export const isAsking = () => box.open;
export const giveUp = () => box.open && box.close();

/** Oddaje `true` tylko po naciśnięciu przycisku z `yes`. */
export function sure(title, text, yes) {
  giveUp();
  const no = el("button", "plain", { textContent: t("Anuluj", "Cancel") });
  const go = el("button", "main", { textContent: yes, disabled: true });
  const tools = el("div", "tools");
  tools.append(no, go);
  box.replaceChildren(el("h3", "", { id: "sure-title", textContent: title }), el("p", "", { textContent: text }), tools);
  return new Promise((done) => {
    let answer = false;
    no.addEventListener("click", giveUp);
    setTimeout(() => (go.disabled = false), READ);
    go.addEventListener("click", ({ detail }) => {
      if (detail > 1) return; // dalszy ciąg klikania, które zaczęło się przed pytaniem
      answer = true;
      box.close();
    });
    box.addEventListener("close", () => done(answer), { once: true });
    since = performance.now();
    box.showModal();
    no.focus();
  });
}

box.addEventListener("pointerdown", (event) => event.target === box && performance.now() - since > READ && giveUp());
box.addEventListener("keydown", (event) => {
  event.stopPropagation(); // lista pod spodem ma swoje skróty
  if (event.repeat && (event.key === "Enter" || event.key === " ")) event.preventDefault();
});
