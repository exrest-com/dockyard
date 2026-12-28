/** Zębatka w rogu okienka: prowadzi prosto do ustawień tego widgetu w Centrum (`widget_settings` w src/center.rs). Wygląd jest w popup.css. */
import { invoke, warms } from "./common.js";

const GEAR = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M8.63 4.26 8.82 2.19H11.18L11.37 4.26A5.9 5.9 0 0 1 13.09 4.97L14.69 3.64 16.36 5.31 15.03 6.91A5.9 5.9 0 0 1 15.74 8.63L17.81 8.82V11.18L15.74 11.37A5.9 5.9 0 0 1 15.03 13.09L16.36 14.69 14.69 16.36 13.09 15.03A5.9 5.9 0 0 1 11.37 15.74L11.18 17.81H8.82L8.63 15.74A5.9 5.9 0 0 1 6.91 15.03L5.31 16.36 3.64 14.69 4.97 13.09A5.9 5.9 0 0 1 4.26 11.37L2.19 11.18V8.82L4.26 8.63A5.9 5.9 0 0 1 4.97 6.91L3.64 5.31 5.31 3.64 6.91 4.97A5.9 5.9 0 0 1 8.63 4.26Z"/><circle cx="10" cy="10" r="2.4"/></svg>';

export const settings = (widget) => invoke("widget_settings", { widget });

export function gear(button, widget) {
  button.innerHTML = GEAR;
  button.addEventListener("click", () => settings(widget));
  warms(button, "center-window");
}
