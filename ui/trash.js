/** Kosz na końcu półki: własny rysunek, ten sam na półce i na podglądzie w centrum. Klasa `full` na rysunku wkłada do środka papiery. */
import { el } from "./common.js";

const DRAWING = `<svg viewBox="1.5 .5 45 45" aria-hidden="true">
  <defs>
    <linearGradient id="bin-wall" x1="0" x2="1"><stop class="b1"/><stop class="b2" offset=".28"/><stop class="b3" offset=".72"/><stop class="b1" offset="1"/></linearGradient>
    <linearGradient id="bin-sheet" x2="0" y2="1"><stop class="p1"/><stop class="p2" offset="1"/></linearGradient>
  </defs>
  <ellipse class="ground" cx="24" cy="44.3" rx="12.5" ry="1.7"/>
  <path class="back" d="M7.5 9.5a16.5 4 0 0 1 33 0L24 13.5z"/>
  <path class="rim" d="M7.5 9.5a16.5 4 0 0 1 33 0"/>
  <g class="papers">
    <path d="M10.5 11 9.8 5.2l4.7-3.7 7 1.3 2.5 13.2-10 .5z"/>
    <path d="m37.3 11.5.9-5.7-4.4-4.3-7.6 1.6L22.5 16l11 .5z"/>
    <path d="m15.5 17-1.7-9.3 5.6-6.2 8.4.7 6 5.6-2.3 9.2z"/>
    <path class="fold" d="m13.8 7.7 6.4 1.5-.8-7.7M20.2 9.2l3.6 6.8M20.2 9.2l7.6-7M20.2 9.2l13.6-1.4M10 5.4l4.3 1M34 8l4-2"/>
  </g>
  <path class="wall" d="M7.5 9.5 11 40.3c.3 2.3 5.8 4 13 4s12.7-1.7 13-4l3.5-30.8c0 2.2-7.4 4-16.5 4s-16.5-1.8-16.5-4z"/>
  <path class="ribs" d="m14.3 17.3 2 21.6M20.6 18.3l.8 22M27.4 18.3l-.8 22M33.7 17.3l-2 21.6"/>
  <path class="glint" d="m10.3 14.5 2.6 23.5"/>
  <path class="rim" d="M7.5 9.5a16.5 4 0 0 0 33 0"/>
</svg>`;

/** Rysunek w takim samym pudełku jak ikony programów. */
export function trashIcon(full = false) {
  const box = el("span", "icon trash", { innerHTML: DRAWING });
  box.classList.toggle("full", full);
  return box;
}
