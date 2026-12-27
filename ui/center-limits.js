/** Wygląd limitów na pasku, w dziale Widgety: próbka na żywo, trzy gotowe wyglądy i to, co można do nich dołożyć. */
import { segment } from "./center-tabs.js";
import { el } from "./common.js";
import { createLimits } from "./limits-bar.js";
import { rings } from "./limits-ring.js";
import { t } from "./words.js";

const LOOKS = [
  ["rings", t("Same pierścienie", "Rings only"), ""],
  ["numbers", t("Pierścienie i liczby", "Rings and numbers"), '<p class="bigger"><b>78</b><b>48</b></p>'],
  ["full", t("Z podpisami", "With labels"), `<p><em>${t("5 godz.", "5 h")}</em><b>78%</b><em>${t("Tydz.", "Week")}</em><b>48%</b></p>`],
];
const ADDED = {
  apart: [t("Osobno", "Separately"), t("Każde konto we własnym polu", "Each account in its own field"), '<rect x="2.5" y="5" width="6.500" height="10" rx="2.500"/><rect x="11" y="5" width="6.500" height="10" rx="2.500"/>'],
  brand: [t("Kolor z logo", "Colour of the logo"), t("Zamiast koloru ze stylu", "Instead of the style's colour"), '<path d="M10 3a7 7 0 1 0 0 14c1.4 0 1.9-.9 1.5-1.9-.5-1.3.2-2.4 1.6-2.4h1.500c1.500 0 2.400-1 2.400-2.600C17 6.100 13.900 3 10 3Z"/>'],
  reset: [t("Odnowienie", "Renewal"), t("O której limit wróci", "When the limit is back"), '<circle cx="10" cy="10" r="6.8"/><path d="M10 6v4.200l2.700 1.600"/>'],
  name: [t("Nazwa konta", "Account name"), t("Obok pierścieni", "Next to the rings"), '<circle cx="10" cy="7" r="3"/><path d="M4.500 16.500c.6-3 2.700-4.500 5.500-4.500s4.900 1.500 5.500 4.500"/>'],
};
const WORDY = ["reset", "name"]; // przy samych pierścieniach nie ma gdzie ich pokazać

/** `change` wysyła jedną zmianę: { option, value }. */
export function createLimitsLook({ row, option, change }) {
  const sample = el("div", "limits-sample", { ariaHidden: "true", inert: true });
  createLimits(sample, () => {}, () => {}, () => {});

  const looks = LOOKS.map(([value, name, extra]) => {
    const [button, picture, both] = [el("button", "look", { ariaPressed: "false", disabled: true }), el("span"), rings("claude")];
    both.set("session", 78);
    both.set("week", 48);
    picture.append(both.node);
    picture.insertAdjacentHTML("beforeend", extra);
    picture.ariaHidden = "true";
    button.append(picture, el("b", "", { textContent: name }));
    button.addEventListener("click", () => change({ option: "detail", value }));
    return [value, button];
  });
  const cards = el("div", "looks", { role: "group", ariaLabel: t("Wygląd limitów", "Look of the limits") });
  cards.append(...looks.map(([, button]) => button));

  const windows = segment(t("Które okno", "Which window"), [["both", t("Oba", "Both")], ["session", t("5 godzin", "5 hours")], ["week", t("Tydzień", "Week")]], (value) => change({ option: "windows", value }));
  const size = segment(t("Wielkość pierścieni", "Size of the rings"), [["small", t("Małe", "Small")], ["normal", t("Zwykłe", "Normal")], ["large", t("Duże", "Large")]], (value) => change({ option: "size", value }));
  const inputs = Object.fromEntries(Object.entries(ADDED).map(([key, [name]]) => [key, option(name)]));
  for (const [key, input] of Object.entries(inputs)) input.addEventListener("change", () => change({ option: key, value: input.checked }));
  const added = Object.fromEntries(Object.entries(ADDED).map(([key, [name, about, icon]]) => [key, row(name, about, icon, inputs[key])]));

  const panel = el("div", "panel");
  panel.append(
    row(t("Limit", "Limit"), t("Co pokazują pierścienie", "What the rings show"), '<path d="M10 2.800a7.200 7.200 0 1 1-6.700 4.600"/><path d="M10 6.300a3.700 3.700 0 1 1-3.500 4.900"/>', windows.node),
    row(t("Wielkość", "Size"), t("Średnica pierścieni", "Diameter of the rings"), '<circle cx="6" cy="12.500" r="3"/><circle cx="13" cy="8.500" r="4.500"/>', size.node),
    ...Object.values(added),
  );
  return {
    sample,
    cards,
    panel,
    show(options) {
      for (const [value, button] of looks) [button.ariaPressed, button.disabled] = [String(options?.detail === value), !options];
      windows.set(options?.windows);
      size.set(options?.size);
      for (const [key, input] of Object.entries(inputs)) {
        const idle = WORDY.includes(key) && options?.detail === "rings";
        input.disabled = !options || idle;
        input.checked = Boolean(options?.[key]);
        added[key].classList.toggle("off", idle);
        added[key].querySelector("small").textContent = idle ? t("Tylko z liczbami", "Only with numbers") : ADDED[key][1];
      }
    },
  };
}
