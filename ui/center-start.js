/** Znak na przycisku Start w dziale „Wygląd”: gotowe rysunki, własny obrazek z dysku albo to, co podaje styl. */
import { el, invoke, onLook } from "./common.js";
import { paint, picture, SIGNS } from "./start-icon.js";
import { t } from "./words.js";

const SIDE = 96; // na pasku ma najwyżej 24 px, więc wystarcza też na duże powiększenie ekranu
const MOST = 20 * 2 ** 20;
const plus = '<svg viewBox="0 0 20 20" class="plus" aria-hidden="true"><path d="M10 4.5v11M4.5 10h11"/></svg>';
const UNREADABLE = t("Nie udało się odczytać tego obrazka. Wybierz plik PNG, SVG, JPG albo ICO.", "The picture could not be read. Choose a PNG, SVG, JPG or ICO file.");

/** Wczytuje obrazek z pliku albo ze schowka. */
export async function pictureFrom(file) {
  if (file.size > MOST) throw UNREADABLE;
  const uri = await new Promise((done, fail) => {
    const reader = new FileReader();
    reader.onload = () => done(reader.result);
    reader.onerror = () => fail(UNREADABLE);
    reader.readAsDataURL(file);
  });
  const image = new Image();
  image.src = uri;
  await image.decode().catch(() => Promise.reject(UNREADABLE));
  if (!image.naturalWidth || !image.naturalHeight) throw UNREADABLE;
  return image;
}

/** Zmniejsza obrazek do kwadratu z zachowaniem proporcji. */
async function shrink(file) {
  const image = await pictureFrom(file);
  const canvas = Object.assign(document.createElement("canvas"), { width: SIDE, height: SIDE });
  const scale = SIDE / Math.max(image.naturalWidth, image.naturalHeight);
  const [w, h] = [image.naturalWidth * scale, image.naturalHeight * scale];
  const pen = canvas.getContext("2d");
  pen.imageSmoothingQuality = "high";
  pen.drawImage(image, (SIDE - w) / 2, (SIDE - h) / 2, w, h);
  return canvas.toDataURL("image/png");
}

/** `say(text)` pokazuje kłopot pod podglądem. Znak w podglądzie rysuje się w `bit`. */
export function createStart({ bit, say }) {
  let look = null;
  const order = (name, args) => invoke(name, args).then(() => say(""), (reason) => say(String(reason)));
  const button = (mark, title) => {
    const node = el("button", "sign-pick", { type: "button", title, ariaLabel: title });
    node.dataset.mark = mark;
    node.addEventListener("click", () => order("start_sign", { mark }));
    return node;
  };

  const auto = el("button", "quiet", { type: "button", textContent: t("Ze stylu", "From the style"), title: t("Taki, jaki pasuje do wybranego stylu", "The one that suits the chosen style") });
  auto.dataset.mark = "auto";
  auto.addEventListener("click", () => order("start_sign", { mark: "auto" }));
  const own = button("own", t("Własny obrazek", "Own picture"));
  const file = el("input", "", { type: "file", accept: "image/*,.ico", hidden: true });
  const add = el("button", "sign-pick", { type: "button", title: t("Wybierz obrazek z dysku", "Choose a picture from the disk"), ariaLabel: t("Wybierz obrazek z dysku", "Choose a picture from the disk"), innerHTML: plus });
  add.addEventListener("click", () => file.click());
  file.addEventListener("change", async () => {
    const [chosen] = file.files;
    file.value = ""; // ten sam plik można wybrać jeszcze raz
    if (!chosen) return;
    try {
      await order("start_own", { image: await shrink(chosen) });
    } catch (reason) {
      say(String(reason));
    }
  });

  const row = el("div", "signs", { role: "group", ariaLabel: t("Ikona przycisku Start", "Start button icon") });
  const drawn = SIGNS.map(([mark, title]) => button(mark, title));
  row.append(auto, ...drawn, own, add, file);
  own.hidden = true;

  onLook(async (next) => {
    look = next;
    paint(bit, look);
    const { mark = "auto", stamp = 0 } = look.sign ?? {};
    for (const node of row.querySelectorAll("[data-mark]")) node.ariaPressed = String(node.dataset.mark === mark);
    for (const node of drawn) paint(node, { ...look, sign: { mark: node.dataset.mark } });
    if (await picture(stamp)) {
      own.hidden = false;
      paint(own, { ...look, sign: { mark: "own", stamp } });
    }
  });
  return row;
}
