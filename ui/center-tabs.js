/** Działy Nakładki i Widgety: u góry rząd kafelków, a pod nim tylko to, co dotyczy wybranego. */
import { el } from "./common.js";

let count = 0;

/** `list` to { id, name, icon, part?, nodes }. `part` to część z src/center.rs, której stan pokazuje kropka na kafelku.
 *  `shown` woła się po zmianie strony, a `hover` ze wskazaną częścią, żeby podgląd pulpitu mógł ją podświetlić. */
export function createTabs(list, { label, hover = () => {}, shown = () => {} }) {
  const mine = (count += 1);
  const [node, row] = [el("div", "tabs"), el("div", "tab-row", { role: "tablist", ariaLabel: label })];
  const tabs = new Map();
  let now = null;

  function open(id) {
    if (!tabs.has(id) || id === now) return;
    now = id;
    for (const [one, { button, panel }] of tabs) {
      const chosen = one === id;
      button.ariaSelected = String(chosen);
      button.tabIndex = chosen ? 0 : -1;
      panel.hidden = !chosen;
    }
    shown(id);
  }

  for (const { id, name, icon, part, nodes } of list) {
    const button = el("button", "tab", { role: "tab", id: `tab-${mine}-${id}`, innerHTML: `<svg viewBox="0 0 20 20" aria-hidden="true">${icon}</svg>` });
    button.append(el("span", "", { textContent: name }));
    const panel = el("div", "tab-page", { role: "tabpanel", id: `page-${mine}-${id}`, hidden: true });
    button.setAttribute("aria-controls", panel.id);
    panel.setAttribute("aria-labelledby", button.id);
    panel.append(...nodes);
    button.addEventListener("click", () => open(id));
    if (part) {
      button.addEventListener("pointerenter", () => hover(part));
      button.addEventListener("pointerleave", () => hover(""));
    }
    row.append(button);
    tabs.set(id, { button, panel, part });
  }

  row.addEventListener("keydown", (event) => {
    const ids = [...tabs.keys()];
    const to = { ArrowRight: ids.indexOf(now) + 1, ArrowLeft: ids.indexOf(now) - 1 + ids.length, Home: 0, End: ids.length - 1 }[event.key];
    if (to === undefined) return;
    event.preventDefault();
    const next = ids[to % ids.length];
    open(next);
    tabs.get(next).button.focus();
  });

  node.append(row, ...[...tabs.values()].map(({ panel }) => panel));
  open(list[0].id);
  return {
    node,
    open,
    /** Na kafelku widać, co jest włączone. */
    mark(state) {
      for (const { button, part } of tabs.values()) if (part) button.classList.toggle("on", Boolean(state[part]));
    },
  };
}

/** Kilka możliwości obok siebie, z których zawsze obowiązuje jedna. `choices` to [wartość, napis]. */
export function segment(label, choices, pick) {
  const node = el("div", "segment", { role: "group", ariaLabel: label });
  const buttons = choices.map(([value, name]) => {
    const button = el("button", "", { textContent: name, ariaPressed: "false", disabled: true });
    button.addEventListener("click", () => pick(value));
    return [value, button];
  });
  node.append(...buttons.map(([, button]) => button));
  return {
    node,
    set(value) {
      for (const [one, button] of buttons) [button.ariaPressed, button.disabled] = [String(one === value), value === undefined];
    },
  };
}
