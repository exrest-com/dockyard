/** Wycina postać ze zrzutu ekranu: jednolite tło dookoła znika, a reszta trafia na mały kwadrat. */
import { pictureFrom } from "./center-start.js";

const SIDE = 96;
const WORK = 480; // większy zrzut zmniejszamy przed liczeniem
const SAME = 26; // tyle może różnić się kolor, który uchodzi jeszcze za tło
const SOFT = 80; // piksel przy krawędzi o takiej różnicy jest już w całości postacią

const canvas = (width, height) => {
  const node = Object.assign(document.createElement("canvas"), { width, height });
  const pen = node.getContext("2d", { willReadFrequently: true });
  pen.imageSmoothingQuality = "high";
  return [node, pen];
};

/** Zdejmuje tło w miejscu. Zwraca ramkę postaci albo `null`, gdy tło nie jest jednolite. */
export function clear({ data, width, height }) {
  const at = (x, y) => (y * width + x) * 4;
  const corners = [at(0, 0), at(width - 1, 0), at(0, height - 1), at(width - 1, height - 1)];
  const empty = corners.every((i) => data[i + 3] < 12);
  const back = [0, 1, 2].map((c) => corners.reduce((sum, i) => sum + data[i + c], 0) / 4);
  const far = (i) => (data[i + 3] < 12 ? 0 : Math.max(...back.map((value, c) => Math.abs(data[i + c] - value))));
  if (!empty) {
    if (corners.some((i) => data[i + 3] < 250 || far(i) > SAME)) return null;
    const gone = new Uint8Array(width * height);
    const queue = [];
    const visit = (x, y) => {
      if (x < 0 || y < 0 || x >= width || y >= height) return;
      const spot = y * width + x;
      if (gone[spot]) return;
      const away = far(spot * 4);
      if (away > SAME) {
        data[spot * 4 + 3] = Math.min(data[spot * 4 + 3], Math.round((255 * Math.min(away, SOFT)) / SOFT));
        return;
      }
      gone[spot] = 1;
      queue.push(spot);
    };
    for (let x = 0; x < width; x += 1) [visit(x, 0), visit(x, height - 1)];
    for (let y = 0; y < height; y += 1) [visit(0, y), visit(width - 1, y)];
    while (queue.length) {
      const spot = queue.pop();
      const [x, y] = [spot % width, Math.floor(spot / width)];
      [visit(x - 1, y), visit(x + 1, y), visit(x, y - 1), visit(x, y + 1)];
    }
    gone.forEach((yes, spot) => yes && (data[spot * 4 + 3] = 0));
  }
  let [left, top, right, bottom] = [width, height, -1, -1];
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      if (data[at(x, y) + 3] < 40) continue;
      [left, top, right, bottom] = [Math.min(left, x), Math.min(top, y), Math.max(right, x), Math.max(bottom, y)];
    }
  }
  const [w, h] = [right - left + 1, bottom - top + 1];
  return w < 6 || h < 6 ? null : { x: left, y: top, w, h };
}

/** Plik albo obrazek ze schowka → `data:` z kwadratem PNG. */
export async function cutout(file) {
  const image = await pictureFrom(file);
  const scale = Math.min(1, WORK / Math.max(image.naturalWidth, image.naturalHeight));
  const [width, height] = [image.naturalWidth, image.naturalHeight].map((size) => Math.max(1, Math.round(size * scale)));
  const [work, pen] = canvas(width, height);
  pen.drawImage(image, 0, 0, width, height);
  const pixels = pen.getImageData(0, 0, width, height);
  const frame = clear(pixels);
  const [square, out] = canvas(SIDE, SIDE);
  if (frame) {
    pen.putImageData(pixels, 0, 0);
    const fit = SIDE / Math.max(frame.w, frame.h);
    out.drawImage(work, frame.x, frame.y, frame.w, frame.h, (SIDE - frame.w * fit) / 2, (SIDE - frame.h * fit) / 2, frame.w * fit, frame.h * fit);
  } else {
    // Zdjęcie: środek, z zaokrągleniem jak u pozostałych twarzy.
    out.beginPath();
    out.roundRect(0, 0, SIDE, SIDE, SIDE * 0.3);
    out.clip();
    const side = Math.min(width, height);
    out.drawImage(image, (width - side) / 2 / scale, (height - side) / 2 / scale, side / scale, side / scale, 0, 0, SIDE, SIDE);
  }
  return square.toDataURL("image/png");
}
