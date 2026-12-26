/** Przestawianie w pionie po lewej: myszą albo Alt ze strzałkami. Organizacja jedzie razem ze swoimi przypiętymi. */
const FAR = 4; // tyle px ręka może zadrżeć przy zwykłym kliknięciu
const EDGE = 28; // tak blisko brzegu lista sama się przewija

const calm = matchMedia("(prefers-reduced-motion: reduce)");
const slide = (node, by) => by && !calm.matches && node.animate([{ transform: `translateY(${by}px)` }, { transform: "none" }], { duration: 180, easing: "cubic-bezier(.2, .8, .2, 1)" });

/** `kinds` to selektory tego, co można przestawiać, od najgłębszego. `done(node, siblings)` dostaje nową kolejność. */
export function makeOrder(box, kinds, done) {
  let held = null;

  const pick = (target) => {
    for (const kind of kinds) {
      const node = target.closest(kind);
      if (node) return { node, kind };
    }
    return null;
  };
  const near = (node, kind, way) => {
    const next = way < 0 ? node.previousElementSibling : node.nextElementSibling;
    return next?.matches(kind) ? next : null;
  };
  const all = (node, kind) => [...node.parentElement.children].filter((each) => each.matches(kind));

  /** Zamienia z sąsiadem, a ten zjeżdża na nowe miejsce. */
  function swap(node, next, way) {
    const before = next.offsetTop;
    way < 0 ? next.before(node) : next.after(node);
    slide(next, before - next.offsetTop);
  }

  function follow() {
    const { node, kind } = held;
    // Trzymany element jest tam, gdzie wskaźnik, a sąsiad ustępuje, gdy minie się jego połowę.
    const top = () => held.y - held.grip + box.scrollTop;
    for (const way of [-1, 1]) {
      for (let next = near(node, kind, way); next; next = near(node, kind, way)) {
        const middle = next.offsetTop + next.offsetHeight / 2;
        if (way < 0 ? top() >= middle : top() + node.offsetHeight <= middle) break;
        swap(node, next, way);
        held.changed = true;
      }
    }
    node.style.transform = `translateY(${top() - node.offsetTop}px)`;
  }

  function scroll() {
    if (!held?.moved) return;
    const { top, bottom } = box.getBoundingClientRect();
    const by = held.y < top + EDGE ? -6 : held.y > bottom - EDGE ? 6 : 0;
    const before = box.scrollTop;
    if (by) box.scrollTop += by;
    if (box.scrollTop !== before) follow();
    requestAnimationFrame(scroll);
  }

  function drop(keep) {
    if (!held) return;
    const { node, moved, changed, next, id } = held;
    held = null;
    if (!moved) return;
    if (box.hasPointerCapture(id)) box.releasePointerCapture(id);
    if (!keep) node.parentElement.insertBefore(node, next);
    const by = new DOMMatrix(getComputedStyle(node).transform).f;
    node.style.transform = "";
    node.classList.remove("held");
    box.classList.remove("ordering");
    slide(node, by);
    done(keep && changed ? node : null, keep && changed ? all(node, kinds.find((kind) => node.matches(kind))) : []);
  }

  box.addEventListener("pointerdown", (event) => {
    // Palec przewija listę, a krzyżyk i strzałka są od czego innego.
    if (event.button || event.pointerType === "touch" || event.target.closest(".round")) return;
    const found = pick(event.target);
    if (found) held = { ...found, id: event.pointerId, from: event.clientY, y: event.clientY, next: found.node.nextSibling };
  });
  box.addEventListener("pointermove", (event) => {
    if (held?.id !== event.pointerId) return;
    if (!(event.buttons & 1)) return drop(true); // puszczony poza listą
    if (!held.moved && !held.node.isConnected) return (held = null); // lista narysowała się w tym czasie od nowa
    held.y = event.clientY;
    if (!held.moved) {
      if (Math.abs(held.y - held.from) < FAR) return;
      held.moved = true;
      held.grip = held.from + box.scrollTop - held.node.offsetTop;
      box.setPointerCapture(event.pointerId); // dopiero teraz, bo inaczej zwykłe kliknięcie nie trafiłoby w przycisk
      held.node.classList.add("held");
      box.classList.add("ordering");
      requestAnimationFrame(scroll);
    }
    follow();
  });
  box.addEventListener("pointerup", () => drop(true));
  box.addEventListener("pointercancel", () => drop(false));
  addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || !held?.moved) return;
    event.stopImmediatePropagation(); // Escape tylko odkłada na miejsce, a okienka nie zamyka
    drop(false);
  }, true);

  box.addEventListener("keydown", (event) => {
    const way = { ArrowUp: -1, ArrowDown: 1 }[event.key];
    if (!way || !event.altKey) return;
    const found = pick(event.target);
    if (!found) return;
    event.preventDefault();
    const next = near(found.node, found.kind, way);
    if (!next) return;
    swap(found.node, next, way);
    event.target.focus({ preventScroll: true }); // przestawiony w dokumencie traci zaznaczenie
    done(found.node, all(found.node, found.kind));
  });

  return { busy: () => Boolean(held?.moved) };
}
