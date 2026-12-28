import { el, iconFor, invoke, listen, onOpen, reconcile } from "./common.js";
import { fit } from "./fit.js";
import { t } from "./words.js";

const SIDE = 8; // odstęp panelu od krawędzi ekranu
const RISE = 8; // o ile panel podjeżdża przy pojawianiu się
const MOTION = { duration: 120, easing: "cubic-bezier(.33, 1, .68, 1)" }; // tak samo rusza miniaturami src/preview.rs

const panel = document.getElementById("panel");
const nodes = new Map();
let app = {}; // aplikacja, której okna są teraz na panelu
let middle = null; // środek panelu wzdłuż paska albo doku przed zmianą, żeby nowy wjechał z tamtego miejsca

function createCard({ id }) {
  const card = el("div", "card", { role: "button" });
  const close = el("button", "close", { ariaLabel: t("Zamknij okno", "Close window") });
  close.innerHTML = '<svg viewBox="0 0 12 12"><path d="m2 2 8 8m0-8-8 8"/></svg>';
  const header = el("header", "");
  header.append(iconFor(app), el("span", "name"), close);
  const stage = el("div", "stage");
  stage.append(el("div", "shot"));
  stage.firstChild.append(iconFor(app));
  card.append(header, stage);

  close.addEventListener("click", (event) => {
    event.stopPropagation();
    invoke("close_window", { id });
  });
  card.addEventListener("click", () => invoke("pick_window", { id }));
  card.addEventListener("mousedown", (event) => event.button === 1 && event.preventDefault()); // bez trybu przewijania
  card.addEventListener("auxclick", ({ button }) => button === 1 && invoke("close_window", { id }));
  return card;
}

function updateCard(card, { title, active, box, width, height }) {
  card.ariaLabel = title;
  card.classList.toggle("active", active);
  card.querySelector(".name").textContent = title;
  if (!box) return card.style.removeProperty("width");
  card.style.width = `${box.width + 20}px`;
  card.querySelector(".stage").style.height = `${box.stage}px`;
  const shot = card.querySelector(".shot");
  shot.classList.toggle("empty", !(width && height));
  Object.assign(shot.style, { width: `${box.shotWidth}px`, height: `${box.shotHeight}px` });
}

const area = (node) => {
  const { offsetWidth: width, offsetHeight: height } = node;
  let [x, y] = [0, 0];
  // Położenie bez przesunięcia z animacji, dlatego nie getBoundingClientRect.
  for (let at = node; at; at = at.offsetParent) {
    x += at.offsetLeft + (at === node ? 0 : at.clientLeft);
    y += at.offsetTop + (at === node ? 0 : at.clientTop);
  }
  return { x, y, width, height };
};

function draw(view) {
  if (view.fresh) leave();
  const same = document.body.classList.contains("shown") && view.target === app.target;
  app = { target: view.target, name: view.name };
  const beside = view.side === "left" || view.side === "right"; // dok stoi z boku ekranu, a panel obok niego
  const boxes = fit(view.windows, (beside ? view.height : view.width) - 2 * SIDE, beside);
  panel.classList.toggle("list", !boxes);
  panel.classList.toggle("stacked", beside);
  const list = view.windows.map((w, i) => ({ ...w, target: w.id, box: boxes?.[i] }));
  reconcile(panel, nodes, list, createCard, updateCard);

  const { offsetWidth: width, offsetHeight: height } = panel;
  const within = (center, size, room) => Math.round(Math.min(Math.max(center - size / 2, SIDE), room - SIDE - size));
  const left = beside ? (view.side === "left" ? SIDE : view.width - SIDE - width) : within(view.center, width, view.width);
  const top = beside ? within(view.middle, height, view.height) : view.below ? SIDE : view.height - SIDE - height;
  // Góra liczona od pasa, a nie `bottom`: okno może jeszcze nie mieć docelowego rozmiaru.
  Object.assign(panel.style, { left: `${left}px`, top: `${top}px`, bottom: "auto" });
  panel.style.setProperty("--at-x", `${-(view.left ?? 0) - left}px`);
  panel.style.setProperty("--at-y", `${-view.top - top}px`);

  const rise = { left: [-RISE, 0], right: [RISE, 0] }[view.side] ?? [0, view.below ? -RISE : RISE]; // od strony paska albo doku
  const now = beside ? top + height / 2 : left + width / 2;
  const way = middle - now;
  const shift = same ? [0, 0] : middle === null ? rise : beside ? [0, way] : [way, 0];
  middle = now;
  const thumbs = boxes
    ? list.filter((w) => w.width && w.height).map(({ id }) => ({ id, area: area(nodes.get(id).querySelector(".shot")) }))
    : [];
  invoke("place_preview", { placement: { seq: view.seq, frame: area(panel), shift, thumbs } });

  document.body.classList.add("shown");
  if (shift[0] || shift[1]) {
    panel.animate([{ transform: `translate(${shift[0]}px, ${shift[1]}px)` }, { transform: "none" }], MOTION);
  }
}

function leave() {
  document.body.classList.remove("shown", "live");
  middle = null;
}

// Podgląd otwiera się poza kursorem. Dopóki mysz się w nim nie ruszy, podświetlenie karty byłoby pozostałością po poprzednim razie.
addEventListener("pointermove", () => document.body.classList.add("live"));
await listen("leave", leave);
await onOpen((view) => view.windows && draw(view));
invoke("preview_ready"); // okno powstaje po najechaniu na program, więc mogło już dostać listę okien
