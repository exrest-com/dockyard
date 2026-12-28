const MAX = { width: 240, height: 150 };
const NARROWEST = 150; // żeby pod wąskim oknem zmieścił się kawałek tytułu
const AROUND = 22; // marginesy karty i przerwa między kartami
const EDGES = 14; // marginesy panelu

const HEAD = 52; // wysokość karty poza miniaturą i przerwa pod nią

/** Rozmiary kart mieszczących się obok siebie albo, gdy `stacked`, jedna pod drugą; `null`, gdy nawet zmniejszone się nie mieszczą. */
export function fit(windows, room, stacked = false) {
  for (const zoom of [1, 0.9, 0.8, 0.7, 0.6]) {
    const boxes = windows.map((w) => box(w, zoom));
    if (stacked) {
      // Wspólna szerokość, żeby karty miały równe brzegi.
      const width = Math.max(...boxes.map((each) => each.width));
      const total = boxes.reduce((sum, { shotHeight }) => sum + shotHeight + HEAD, EDGES);
      if (total <= room) return boxes.map((each) => ({ ...each, width, stage: each.shotHeight }));
      continue;
    }
    const total = boxes.reduce((sum, { width }) => sum + width + AROUND, EDGES);
    // Wspólna wysokość, żeby miniatury stały w jednej linii.
    const stage = Math.max(...boxes.map(({ shotHeight }) => shotHeight));
    if (total <= room) return boxes.map((each) => ({ ...each, stage }));
  }
  return null;
}

function box({ width, height }, zoom) {
  const [w, h] = [MAX.width * zoom, MAX.height * zoom];
  // Małych okien nie powiększamy; brak obrazu dostaje kafelek z ikoną.
  const scale = width && height ? Math.min(w / width, h / height, 1) : 0;
  const [shotWidth, shotHeight] = scale ? [width * scale, height * scale] : [w * 0.75, h];
  return {
    width: Math.round(Math.max(shotWidth, NARROWEST)),
    shotWidth: Math.max(1, Math.round(shotWidth)),
    shotHeight: Math.max(1, Math.round(shotHeight)),
  };
}
