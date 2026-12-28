/** Ikona asystenta w dziale „Asystent”: nasze rysunki, ikony asystentów zainstalowanych na tym komputerze i własny obrazek.
 *
 *  const marks = createMarks({ say });
 *  `marks.ask()` sprawdza, jakie programy są teraz na komputerze */
import { MARKS, pictureOf, sample, shownOf } from "./agent-sign.js";
import { pictureFrom } from "./center-start.js";
import { el, invoke, onLook } from "./common.js";
import { cutout } from "./cutout.js";
import { t } from "./words.js";

const SIDE = 96; // ikona ma najwyżej 24 px, więc wystarcza też na duże powiększenie ekranu
const WORK = 256;
const plus = '<svg viewBox="0 0 20 20" class="plus" aria-hidden="true"><path d="M10 4.5v11M4.5 10h11"/></svg>';

const canvas = (width, height = width) => {
  const node = Object.assign(document.createElement("canvas"), { width, height });
  const pen = node.getContext("2d", { willReadFrequently: true });
  pen.imageSmoothingQuality = "high";
  return [node, pen];
};
async function imageOf(uri) {
  const image = Object.assign(new Image(), { src: uri });
  await image.decode();
  return image;
}

/** Tło dla znaku, który zniknąłby na ciemnym albo na jasnym szkle: jest prawie cały biały albo prawie cały czarny. */
function backing(data) {
  let [light, dark, all] = [0, 0, 0];
  for (let i = 0; i < data.length; i += 4) {
    if (data[i + 3] < 128) continue;
    const parts = [data[i], data[i + 1], data[i + 2]];
    all += 1;
    light += Math.min(...parts) > 205;
    dark += Math.max(...parts) < 60;
  }
  if (light > all * 0.9) return "#26282c";
  return dark > all * 0.9 ? "#f3f3f4" : null;
}

/** Układa obrazek na kole. Pełny wypełnia je aż po brzeg, a sam znak bez tła mieści się w nim cały. Zwraca adres `data:`. */
export function rounded(image) {
  const scale = WORK / Math.max(image.naturalWidth, image.naturalHeight);
  const [width, height] = [image.naturalWidth, image.naturalHeight].map((size) => Math.max(1, Math.round(size * scale)));
  const [work, pen] = canvas(width, height);
  pen.drawImage(image, 0, 0, width, height);
  const { data } = pen.getImageData(0, 0, width, height);
  const seen = [];
  let [left, top, right, bottom] = [width, height, -1, -1];
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      if (data[(y * width + x) * 4 + 3] < 40) continue;
      seen.push([x, y]);
      [left, top, right, bottom] = [Math.min(left, x), Math.min(top, y), Math.max(right, x), Math.max(bottom, y)];
    }
  }
  if (!seen.length) throw t("Ten obrazek jest pusty.", "This picture is empty.");
  const [middle, centre] = [(left + right + 1) / 2, (top + bottom + 1) / 2];
  const [wide, tall] = [right - left + 1, bottom - top + 1];
  const short = Math.min(wide, tall);
  const away = seen.map(([x, y]) => Math.hypot(x + 0.5 - middle, y + 0.5 - centre));
  // Koło zajmuje 78% kwadratu. Postać z czułkiem albo uszami zajmuje mniej i nie może ich stracić.
  const full = seen.length > wide * tall * 0.77 && away.filter((far) => far <= short / 2).length > Math.PI * (short / 2) ** 2 * 0.94;
  const size = full ? short : 2 * away.reduce((most, far) => Math.max(most, far), 1);
  const [round, out] = canvas(SIDE);
  const back = full ? null : backing(data);
  if (back) {
    out.fillStyle = back;
    out.arc(SIDE / 2, SIDE / 2, SIDE / 2, 0, 7);
    out.fill();
  }
  const grow = (SIDE / size) * (back ? 0.72 : 1);
  out.drawImage(work, SIDE / 2 - middle * grow, SIDE / 2 - centre * grow, width * grow, height * grow);
  return round.toDataURL("image/png");
}

/** `say(text)` pokazuje kłopot pod podglądem. */
export function createMarks({ say }) {
  const node = el("div", "marks-all");
  const order = (name, args) => invoke(name, args).then(() => say(""), (reason) => say(String(reason)));
  const row = (label) => el("div", "marks", { role: "group", ariaLabel: label });
  function tile(name, mark, uri, run) {
    const button = el("button", "mark-pick", { type: "button" });
    button.dataset.pick = mark;
    button.append(sample(mark, uri), el("span", "", { textContent: name }));
    button.addEventListener("click", run);
    return button;
  }
  const choose = (mark) => () => order("agent_sign", { mark });

  const drawn = row(t("Ikona asystenta", "Assistant icon"));
  drawn.append(...MARKS.map(([mark, name]) => tile(name, mark, undefined, choose(mark))));

  const FROM = t("Z programów na tym komputerze", "From programs on this computer");
  const title = el("h3", "", { textContent: FROM, hidden: true });
  const apps = row(FROM);
  apps.hidden = true;

  const OWN = t("Własny obrazek", "Own picture");
  const own = row(OWN);
  const file = el("input", "", { type: "file", accept: "image/*,.ico", hidden: true });
  const add = el("button", "mark-pick add", { type: "button", innerHTML: plus });
  add.append(el("span", "", { textContent: t("Wybierz plik", "Choose a file") }));
  add.addEventListener("click", () => file.click());
  const drop = el("button", "quiet", { type: "button", textContent: t("Usuń obrazek", "Remove the picture"), hidden: true });
  drop.addEventListener("click", () => {
    order("agent_own", { image: null, source: null });
    add.focus({ preventScroll: true });
  });
  own.append(add, drop, file);
  node.append(drawn, title, apps, el("h3", "", { textContent: OWN }), own, el("p", "tip", { textContent: t(
    "Obrazek można też wkleić: zrób zrzut (Win+Shift+S) i naciśnij tu Ctrl+V. Jednolite tło zrzutu zniknie samo.",
    "You can also paste a picture: take a screenshot (Win+Shift+S) and press Ctrl+V here. A plain background of a screenshot goes away by itself.",
  ) }));

  async function take(from, cut) {
    if (!from) return;
    try {
      const image = cut ? await imageOf(await cutout(from)) : await pictureFrom(from);
      await order("agent_own", { image: rounded(image), source: null });
    } catch (reason) {
      say(String(reason));
    }
  }
  file.addEventListener("change", () => {
    const [one] = file.files;
    file.value = ""; // ten sam plik można wybrać jeszcze raz
    take(one, false);
  });
  addEventListener("paste", (event) => {
    if (!node.checkVisibility() || event.target.closest?.("input, textarea")) return;
    const image = [...(event.clipboardData?.files ?? [])].find(({ type }) => type.startsWith("image/"));
    if (!image) return say(t("W schowku nie ma obrazka.", "There is no picture in the clipboard."));
    event.preventDefault();
    take(image, true);
  });

  let look = null;
  let found = null; // programy z komputera; `null`, dopóki nie wiadomo
  let turn = 0;
  async function draw() {
    if (!look) return;
    const mine = (turn += 1);
    const { agent_picture: { stamp = 0, app = "" } = {} } = look;
    const [shown, mineOwn] = await Promise.all([shownOf(look), pictureOf("own", stamp)]);
    if (mine !== turn) return;

    const old = own.querySelector('[data-pick="own"]');
    if (old?.uri !== (mineOwn ?? undefined)) {
      const held = old?.contains(document.activeElement);
      old?.remove();
      if (mineOwn) {
        const fresh = Object.assign(tile(t("Obrazek", "Picture"), "own", mineOwn, choose("own")), { uri: mineOwn });
        own.prepend(fresh);
        if (held) fresh.focus({ preventScroll: true });
      }
    }
    drop.hidden = !mineOwn;

    // Program mógł zniknąć z komputera, a jego ikona dalej stoi na pasku.
    apps.querySelector(".left")?.remove();
    if (found && shown.mark === "app" && !found.some(({ target }) => target === app)) {
      const left = tile(t("Z programu", "From a program"), "app", shown.uri, choose("app"));
      left.classList.add("left");
      left.dataset.target = app;
      apps.append(left);
    }
    title.hidden = apps.hidden = !apps.children.length;
    for (const button of node.querySelectorAll("[data-pick]")) {
      const { pick, target = "" } = button.dataset;
      button.ariaPressed = String(pick === shown.mark && (pick !== "app" || target === app));
    }
  }
  onLook((next) => {
    look = next;
    draw();
  });

  let asked = 0;
  async function ask() {
    const mine = (asked += 1);
    const list = (await invoke("agent_apps").catch(() => null)) ?? [];
    const ready = await Promise.all(list.map(async (app) => {
      try {
        return { ...app, round: rounded(await imageOf(app.icon)) };
      } catch {
        return null; // program bez ikony
      }
    }));
    if (mine !== asked) return;
    const next = ready.filter(Boolean);
    if (JSON.stringify(next) !== JSON.stringify(found)) {
      found = next;
      apps.replaceChildren(...found.map(({ name, target, round }) => {
        const button = tile(name, "app", round, () => order("agent_own", { image: round, source: target }));
        button.dataset.target = target;
        return button;
      }));
    }
    draw();
  }
  return { node, ask };
}
