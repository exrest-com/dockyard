/** Siatka Launchpada w dziale „Nakładki”: te same kontrolki, co w Launchpadzie, i mały obraz ekranu, który z nich wyjdzie. */
import { el, invoke, onLook } from "./common.js";
import { arrange, createGrid } from "./launchpad-grid.js";
import { t } from "./words.js";

/** `on` mówi, czy część programu jest włączona. */
export function createPad({ say, on }) {
  let edges = { top: 0, bottom: 0, left: 0, right: 0 }; // miejsce na pasek i dok
  let has = false; // czy obecny styl otwiera programy Launchpadem

  // Launchpad zajmuje cały ekran, a bez naszego paska u góry kończy się nad paskiem na dole.
  const space = () => ({ width: screen.width, height: document.documentElement.dataset.edge === "top" ? screen.height : screen.availHeight, ...edges });

  const [field, icons, dots] = [el("i", "field"), el("div", "icons"), el("div", "dots")];
  const dock = el("i", "dock");
  dots.append(...Array.from({ length: 3 }, () => el("i")));
  const picture = el("div", "monitor", { ariaHidden: "true" });
  picture.append(field, icons, dots, dock);

  /** Wszystko w częściach szerokości albo wysokości ekranu, więc obraz pasuje do każdej wielkości. */
  function draw(grid) {
    const { width, height } = space();
    const { cols, rows, per, icon, cell, left, top } = arrange(space(), grid);
    const share = (part, whole) => `${(100 * part) / whole}%`;
    picture.style.aspectRatio = `${width} / ${height}`;
    const side = edges.left ? "left" : edges.right ? "right" : "bottom";
    picture.dataset.dock = side;
    picture.style.setProperty("--low", share(edges.bottom, height));
    picture.style.setProperty("--dock", side === "bottom" ? share(edges.bottom, height) : share(edges[side], width));
    picture.style.setProperty("--middle", share((width + edges.left - edges.right) / 2, width));
    Object.assign(icons.style, {
      left: share(left, width), top: share(top, height), width: share(cols * cell.width, width), height: share(rows * cell.height, height),
      gridTemplateColumns: `repeat(${cols}, 1fr)`, gridTemplateRows: `repeat(${rows}, 1fr)`,
    });
    icons.style.setProperty("--size", share(icon, cell.width));
    while (icons.childElementCount > per) icons.lastChild.remove();
    while (icons.childElementCount < per) icons.append(el("i"));
    dock.hidden = !edges[side];
  }

  const mesh = createGrid({ measure: (grid) => arrange(space(), grid), apply: draw, say });
  const about = el("p", "absent");
  const node = el("div", "pad");
  node.append(picture, mesh.node, about);

  function refresh() {
    const why = !on("launchpad") ? t("Launchpad jest wyłączony.", "Launchpad is off.")
      : !on("bar") ? t("Launchpad działa tylko z paskiem Dockyard.", "Launchpad only works with the Dockyard bar.")
      : !has ? t("W tym stylu programy otwiera Start. Launchpad wybierzesz w dziale Wygląd.", "In this style, Start opens programs. Choose Launchpad in the Look section.") : "";
    about.textContent = why;
    about.hidden = !why;
    picture.hidden = mesh.node.hidden = Boolean(why);
  }

  onLook(({ style }) => {
    has = style.launcher === "launchpad"; // sam styl, bo wyłączniki mają własne powody
    refresh();
    ask(); // z układem zmienia się też miejsce na dok
  });

  /** Bez odpowiedzi zostaje to, co było. */
  async function ask() {
    const told = await mesh.ask(invoke("launchpad_grid_kept")).catch(() => null);
    if (told) edges = { top: told.top, bottom: told.bottom, left: told.left ?? 0, right: told.right ?? 0 };
    draw(mesh.grid);
    mesh.draw();
  }

  return { node, refresh, ask, flush: mesh.flush };
}
