import { el, invoke, onOpen } from "./common.js";
import { locale, t } from "./words.js";
import { monthDays } from "./month.js";

const $ = (id) => document.getElementById(id);
const format = (options) => new Intl.DateTimeFormat(locale, options);
const heading = format({ month: "long", year: "numeric" });
const full = format({ dateStyle: "full" });
const short = format({ weekday: "short" });
let offset = 0; // miesiące od bieżącego

function draw() {
  const now = new Date();
  const shown = new Date(now.getFullYear(), now.getMonth() + offset, 1);
  $("today").textContent = full.format(now);
  $("month").textContent = heading.format(shown);
  const days = monthDays(shown.getFullYear(), shown.getMonth());
  $("dates").replaceChildren(
    ...days.slice(0, 7).map((day) => el("span", "weekday", { textContent: short.format(day).replace(".", "") })),
    ...days.map((day) => {
      const node = el("span", "", { textContent: day.getDate(), title: full.format(day) });
      node.classList.toggle("other", day.getMonth() !== shown.getMonth());
      node.classList.toggle("sunday", day.getDay() === 0);
      node.classList.toggle("now", day.toDateString() === now.toDateString());
      return node;
    }),
  );
}

function turn(by) {
  offset = by ? offset + by : 0;
  draw();
}

$("back").addEventListener("click", () => turn(-1));
$("forward").addEventListener("click", () => turn(1));
$("month").addEventListener("click", () => turn(0));
$("dates").addEventListener("wheel", ({ deltaY }) => turn(Math.sign(deltaY) || 1), { passive: true });
$("notifications").addEventListener("click", () => invoke("open_popup", { name: "notices", area: { x: 0, y: 0, width: innerWidth, height: innerHeight } }));
addEventListener("keydown", ({ key }) => {
  if (key === "Escape") invoke("close_popup");
  else if (key === "ArrowLeft") turn(-1);
  else if (key === "ArrowRight") turn(1);
});
draw();
onOpen(() => turn(0));
