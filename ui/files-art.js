/** Obrazki okna „Pliki”: własne ikony, foldery w kolorze akcentu, miniatury i ikony z Windows. */
import { el, invoke } from "./common.js";
import { ending, roomOf } from "./files-words.js";

/* Klasy w środku mówią, która część rusza się po najechaniu, a `pane` daje jej lekkie wypełnienie (files.css). */
const SHAPES = {
  back: '<path class="left" d="m12 5-5 5 5 5"/>', next: '<path class="right" d="m8 5 5 5-5 5"/>', up: '<path class="rise" d="m5 9 5-5 5 5M10 4v12"/>',
  home: '<path class="hop" d="M3.5 9.5 10 4l6.500 5.500V16h-4.200v-4H7.700v4H3.500z"/>',
  recent: '<circle class="pane" cx="10" cy="10" r="6.800"/><path class="hand" d="M10 6.300V10l2.600 1.600"/>',
  desktop: '<rect class="hop pane" x="2.800" y="4" width="14.400" height="9.600" rx="1.900"/><path d="M7.300 16.500h5.400M10 13.600v2.900"/>',
  documents: '<g class="hop"><path class="pane" d="M5 4.600A1.600 1.600 0 0 1 6.600 3h4.600L15 6.800v8.600a1.600 1.600 0 0 1-1.600 1.600H6.600A1.600 1.600 0 0 1 5 15.400z"/><path d="M11 3.200V7h3.800M7.800 10.200h4.400M7.800 13h3"/></g>',
  downloads: '<path class="sink" d="M10 3.200v8.300M6.700 8.400l3.300 3.300 3.300-3.300"/><path class="pane" d="M3.200 12.600v2.300a1.900 1.900 0 0 0 1.900 1.900h9.800a1.900 1.900 0 0 0 1.900-1.900v-2.300"/>',
  pictures: '<rect class="pane" x="2.800" y="4" width="14.400" height="12" rx="2"/><path class="hop" d="m3.400 14.300 3.800-4 2.900 2.900 2.200-2.200 4.200 4"/><path class="blink" d="M13 7.600h.01"/>',
  music: '<g class="tilt"><path class="pane" d="M7.600 14.600a2.100 2.100 0 1 1-4.200 0 2.100 2.100 0 0 1 4.200 0zM16.200 13a2.100 2.100 0 1 1-4.200 0 2.100 2.100 0 0 1 4.200 0z"/><path d="M7.600 14.600V5.200l8.600-1.800V13M7.600 8.200l8.600-1.800"/></g>',
  videos: '<rect class="pane" x="2.800" y="4.500" width="14.400" height="11" rx="2"/><path class="grow" d="M8.500 7.700v4.600l3.900-2.300z"/>',
  drive: '<path d="M3 11.200 5.100 5.400a1.700 1.700 0 0 1 1.600-1.100h6.600a1.700 1.700 0 0 1 1.600 1.100L17 11.200"/><path class="pane" d="M3 11.200h14v2.900a1.700 1.700 0 0 1-1.700 1.700H4.700A1.700 1.700 0 0 1 3 14.100z"/><path class="blink" d="M11.700 13.500h.01M14.200 13.500h.01"/>',
  removable: '<path class="hop" d="M7 8V3.300h6V8M9 5.600h.01M11 5.600h.01"/><path class="pane" d="M5.300 9.600A1.600 1.600 0 0 1 6.900 8h6.200a1.600 1.600 0 0 1 1.600 1.600V14a2.800 2.800 0 0 1-2.800 2.800H8.100A2.800 2.800 0 0 1 5.300 14z"/>',
  network: '<path d="M4.300 7.200 5.600 3.900a1.400 1.400 0 0 1 1.300-.9h6.200a1.400 1.400 0 0 1 1.300.9l1.300 3.300"/><path class="pane" d="M4.300 7.200h11.400v2.200a1.500 1.500 0 0 1-1.500 1.500H5.800a1.500 1.500 0 0 1-1.500-1.500z"/><path d="M10 10.900v3.300M3 16h4.700M12.300 16H17"/><circle class="grow" cx="10" cy="16" r="1.800"/>',
  portable: '<rect class="pane" x="4" y="3" width="12" height="9.800" rx="2"/><path class="blink" d="M7 10h.01"/><path d="M9.500 10h3.500"/><path class="sink" d="M10 12.800v1.900a2 2 0 0 0 2 2h4.200"/>',
  disc: '<circle class="pane" cx="10" cy="10" r="6.800"/><circle class="grow" cx="10" cy="10" r="2"/><path class="turn" d="M6.300 10A3.700 3.700 0 0 1 10 6.300"/>',
  computer: '<rect class="hop pane" x="4" y="4" width="12" height="8.800" rx="1.800"/><path d="M2.500 15.800h15"/>',
  search: '<g class="tilt"><circle cx="8.800" cy="8.800" r="4.700"/><path d="m12.300 12.300 3.900 3.900"/></g>',
  grid: '<rect class="nw" x="4" y="4" width="5" height="5" rx="1.200"/><rect class="ne" x="11" y="4" width="5" height="5" rx="1.200"/><rect class="sw" x="4" y="11" width="5" height="5" rx="1.200"/><rect class="se" x="11" y="11" width="5" height="5" rx="1.200"/>',
  list: '<path class="right" d="M4 5.500h12"/><path d="M4 10h12"/><path class="left" d="M4 14.500h12"/>',
  columns: '<rect x="3" y="4" width="14" height="12" rx="1.800"/><path class="left" d="M7.700 4v12"/><path class="right" d="M12.300 4v12"/>',
  gallery: '<rect class="grow" x="3" y="4" width="14" height="8" rx="1.600"/><path d="M4 15.500h2M9 15.500h2M14 15.500h2"/>',
  sort: '<path class="sink" d="M6 4v12m-2.500-2.500L6 16l2.500-2.500"/><path class="rise" d="M14 16V4m-2.500 2.500L14 4l2.500 2.500"/>',
  share: '<path class="rise" d="M10 12V3.500M7 6.300l3-2.800 3 2.800"/><path d="M6 9H5a.8.8 0 0 0-.8.8v5.900a.8.8 0 0 0 .8.800h10a.8.8 0 0 0 .8-.8V9.800A.8.8 0 0 0 15 9h-1"/>',
  bin: '<path class="lid" d="M4 5.800h12M8 5.800V4.300A1.100 1.100 0 0 1 9.100 3.200h1.800A1.100 1.100 0 0 1 12 4.300v1.500"/><path class="pane" d="m5.500 5.800.7 9.500a1.600 1.600 0 0 0 1.600 1.500h4.400a1.600 1.600 0 0 0 1.600-1.500l.7-9.500"/><path d="M8.500 9v4.500M11.500 9v4.500"/>',
  minimize: '<path class="sink" d="M5 10.500h10"/>', close: '<path class="turn" d="m5.500 5.500 9 9m0-9-9 9"/>',
  maximize: '<rect class="grow" x="5.200" y="5.200" width="9.600" height="9.600" rx="2"/>',
  restore: '<path class="rise" d="M8 5.500v-.3a1.700 1.700 0 0 1 1.700-1.700h5.100a1.700 1.700 0 0 1 1.700 1.700v5.100a1.700 1.700 0 0 1-1.700 1.700h-.3"/><rect class="sink" x="3.500" y="7.500" width="9" height="9" rx="1.900"/>',
  copy: '<rect class="sink" x="7.500" y="7" width="8.500" height="9.500" rx="1.600"/><path d="M12.500 7V5A1.500 1.500 0 0 0 11 3.500H5.500A1.500 1.500 0 0 0 4 5v6.500A1.500 1.500 0 0 0 5.500 13h2"/>',
  tick: '<path d="m5 10.500 3.300 3.300L15 7"/>', dots: '<path d="M5 10h.01M10 10h.01M15 10h.01"/>',
};
export const icon = (name) => `<svg class="i" viewBox="0 0 20 20" aria-hidden="true">${SHAPES[name]}</svg>`;

/** Po najechaniu przód się uchyla (files.css). */
const FOLDER = `<svg class="fold" viewBox="0 0 64 52" aria-hidden="true"><path class="rear" d="M4 11a6 6 0 0 1 6-6h13.400a6 6 0 0 1 4.400 1.900L32 11.400h22a6 6 0 0 1 6 6V41a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z"/><g class="front"><path class="face" d="M4 20.500a5 5 0 0 1 5-5h46a5 5 0 0 1 5 5V41a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z"/><path class="rim" d="M4.500 20.500A5 5 0 0 1 9 16h46a5 5 0 0 1 4.500 4.500"/></g></svg>`;
/** Duże dyski, każdy rodzaj inny. */
const DRIVES = {
  drive: `<svg class="fold" viewBox="0 0 64 52" aria-hidden="true"><path class="rear" d="M13.500 9.500A6 6 0 0 1 19 6h26a6 6 0 0 1 5.500 3.500L60 31H4z"/><path class="face" d="M4 30a3 3 0 0 1 3-3h50a3 3 0 0 1 3 3v10a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z"/><circle class="lamp" cx="51" cy="36.500" r="2.400"/><path class="rim" d="M10 36.500h16"/></svg>`,
  portable: `<svg class="fold" viewBox="0 0 64 52" aria-hidden="true"><path class="rear" d="M30 40h4v3a5 5 0 0 0 5 5h17v3H38a8 8 0 0 1-8-8z"/><rect class="face" x="11" y="3" width="42" height="38" rx="7"/><path class="rim" d="M11.500 10A6.500 6.500 0 0 1 18 3.500h28a6.500 6.500 0 0 1 6.500 6.500M19 33h13"/><circle class="lamp" cx="45" cy="33" r="2.400"/></svg>`,
  removable: `<svg class="fold" viewBox="0 0 64 52" aria-hidden="true"><path class="rear" d="M42 15h14a3 3 0 0 1 3 3v16a3 3 0 0 1-3 3H42z"/><path class="lamp" d="M49 20h5v4h-5zM49 28h5v4h-5z"/><rect class="face" x="5" y="10" width="40" height="32" rx="9"/><path class="rim" d="M5.500 19a8.500 8.500 0 0 1 8.500-8.500h22a8.500 8.500 0 0 1 8.500 8.500"/><circle class="lamp" cx="15" cy="26" r="2.600"/></svg>`,
  network: `<svg class="fold" viewBox="0 0 64 52" aria-hidden="true"><path class="rear" d="M17 5.500A5 5 0 0 1 21.500 3h21A5 5 0 0 1 47 5.500L54 20H10zM30.500 34h3v7h-3zM8 44h17v3H8zM39 44h17v3H39z"/><path class="face" d="M10 19.500a3 3 0 0 1 3-3h38a3 3 0 0 1 3 3V29a5 5 0 0 1-5 5H15a5 5 0 0 1-5-5z"/><circle class="lamp" cx="46.500" cy="25.500" r="2.200"/><circle class="face" cx="32" cy="45.500" r="5.500"/></svg>`,
  disc: `<svg class="fold" viewBox="0 0 64 52" aria-hidden="true"><circle class="face" cx="32" cy="26" r="22"/><path class="rim" d="M16 26a16 16 0 0 1 16-16M22 26a10 10 0 0 1 10-10"/><circle class="rear" cx="32" cy="26" r="7.500"/><circle class="lamp" cx="32" cy="26" r="2.600"/></svg>`,
};
/** Który obrazek ma dysk, mały i duży. */
export const shapeOf = ({ kind, portable }) => ({ fixed: portable ? "portable" : "drive", removable: "removable", network: "network", disc: "disc" })[kind] ?? "drive";

/** Pasek zajętości dysku. */
export function meter(drive) {
  const bar = el("i", "meter", { ariaHidden: "true" });
  bar.append(el("i", ""));
  fillMeter(bar, drive);
  return bar;
}
export function fillMeter(bar, drive) {
  const { used } = roomOf(drive);
  bar.hidden = used === null;
  bar.firstChild.style.width = `${Math.max(used ? 2 : 0, (used ?? 0) * 100).toFixed(1)}%`;
}
/** Dopóki nie ma ikony z Windows i gdy jej zabraknie. */
const SHEET = `<svg class="doc" viewBox="0 0 48 60" aria-hidden="true"><path d="M5 7a5 5 0 0 1 5-5h20l13 13v38a5 5 0 0 1-5 5H10a5 5 0 0 1-5-5z"/><path class="corner" d="m30 2 13 13H34a4 4 0 0 1-4-4z"/><path class="lines" d="M13 26h22M13 33h22M13 40h14"/></svg>`;

/* ---- kolejka ---- */

const AT_ONCE = 4;
const ROOM = 24_000_000; // tyle znaków obrazków trzymamy; starsze wczytają się od nowa
const kept = new Map(); // klucz → wartość; najdawniej użyte pierwsze
let weight = 0;
const jobs = new Map(); // klucz → { ask, waiting, running }
let running = 0;
const heavy = (value) => (typeof value === "string" ? value.length : 300);

function keep(key, value) {
  kept.set(key, value);
  weight += heavy(value);
  for (const [old, thing] of kept) {
    if (weight <= ROOM || old === key) break;
    kept.delete(old);
    weight -= heavy(thing);
  }
}

function recall(key) {
  const value = kept.get(key);
  if (value === undefined) return;
  kept.delete(key);
  kept.set(key, value);
  return value;
}

function pump() {
  while (running < AT_ONCE) {
    // Od końca: ostatnio dopisane jest tym, na co człowiek właśnie patrzy.
    const next = [...jobs].filter(([, job]) => !job.running).at(-1);
    if (!next) return;
    const [key, job] = next;
    job.running = true;
    running++;
    job.ask().catch(() => null).then((value) => {
      running--;
      jobs.delete(key);
      if (value !== null || key[0] !== "i") keep(key, value); // brak miniatury pamiętamy, brak ikony to chwilowy kłopot
      for (const done of job.waiting) done(value);
      pump();
    });
  }
}

/** Woła `done` z odpowiedzią albo z `null`. Zwraca odwołanie: nikt już nie czeka, więc program nie musi tego szukać. */
function want(key, ask, done) {
  const ready = recall(key);
  if (ready !== undefined) {
    done(ready);
    return () => {};
  }
  let job = jobs.get(key);
  if (!job) {
    jobs.set(key, (job = { ask, waiting: new Set(), running: false }));
    queueMicrotask(pump);
  }
  job.waiting.add(done);
  return () => {
    job.waiting.delete(done);
    if (!job.waiting.size && !job.running) jobs.delete(key);
  };
}

/* ---- rysowanie ---- */

/** Tych ikon nie da się pamiętać dla rozszerzenia, bo każdy plik ma swoją. */
const OWN = new Set(["exe", "lnk", "ico", "url"]);
/** Tu miniatury nie bywa, więc nie ma po co pytać. */
const PLAIN = new Set("exe lnk ico url dll sys msi bat cmd ps1 txt log ini cfg json xml yml yaml toml zip rar 7z gz tar iso ttf otf woff woff2 db dat bin tmp".split(" "));
export const PHOTOS = new Set("jpg jpeg jfif png gif webp bmp tif tiff heic heif avif raw cr2 nef arw dng svg".split(" "));
export const MEDIA = new Set("mp4 mkv mov avi webm wmv m4v mp3 flac m4a wav ogg opus wma aac".split(" "));

const pixels = (size) => Math.min(1600, Math.ceil((size * devicePixelRatio) / 32) * 32);
const mark = (entry) => `${entry.path}|${entry.changed ?? ""}`;
const picture = (path, size, kind) => () => invoke("files_image", { path, size, kind });

/** Rysuje plik albo folder w `box`. `large` to miniatura, `small` ikona, w pikselach strony.
    `drive` to dysk, gdy rysujemy jego. */
export function paint(box, entry, { large, small }, drive = null) {
  const stops = []; // odpowiedź z pamięci przychodzi od razu, jeszcze przed końcem pytania
  const set = (uri, kind) => {
    const image = el("img", kind, { src: uri, alt: "", draggable: false });
    if (kind === "thumb") image.onload = () => {
      const shape = image.naturalWidth / image.naturalHeight;
      // Dokument jest wysoki: przycięty do poziomego kafelka straciłby treść.
      image.classList.toggle("sheet", !PHOTOS.has(ending(entry)) && shape < 0.9);
      image.classList.toggle("whole", shape < 1.15 || shape > 2.1);
    };
    box.replaceChildren(image);
    box.classList.remove("wait");
  };
  if (entry.folder) {
    box.innerHTML = drive ? DRIVES[shapeOf(drive)] : FOLDER;
    return () => {};
  }
  const end = ending(entry);
  const plain = () => {
    const size = pixels(small);
    box.innerHTML = SHEET;
    box.classList.remove("wait");
    stops.push(want(`i${size}|${OWN.has(end) ? mark(entry) : `.${end}`}`, picture(entry.path, size, "icon"), (uri) => uri && set(uri, "sign")));
  };
  if (PLAIN.has(end)) plain();
  else {
    const size = pixels(large);
    box.replaceChildren();
    box.classList.add("wait");
    stops.push(want(`t${size}|${mark(entry)}`, picture(entry.path, size, "thumb"), (uri) => (uri ? set(uri, "thumb") : plain())));
  }
  return () => stops.forEach((stop) => stop());
}

/** Szczegóły pliku (`files_info`) przez tę samą kolejkę. */
export const facts = (entry, done) => want(`f|${mark(entry)}`, () => invoke("files_info", { path: entry.path }), done);
