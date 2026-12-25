/** Obrazki okna „Pliki”: własne ikony, foldery w kolorze akcentu, miniatury i ikony z Windows. */
import { el, invoke } from "./common.js";
import { ending } from "./files-words.js";

/* Klasy w środku mówią, która część rusza się po najechaniu (files.css). */
const SHAPES = {
  back: '<path class="left" d="m12 5-5 5 5 5"/>', next: '<path class="right" d="m8 5 5 5-5 5"/>', up: '<path class="rise" d="m5 9 5-5 5 5M10 4v12"/>',
  home: '<path class="hop" d="M3.5 9.5 10 4l6.500 5.500V16h-4.200v-4H7.700v4H3.500z"/>',
  recent: '<circle cx="10" cy="10" r="6.5"/><path class="hand" d="M10 6.500V10l2.500 1.500"/>',
  desktop: '<rect class="hop" x="3" y="4" width="14" height="9.500" rx="1.6"/><path d="M7.500 16.500h5M10 13.500v3"/>',
  documents: '<path class="hop" d="M5.500 4.300A1.300 1.300 0 0 1 6.800 3h4.700L15 6.500v9.200a1.300 1.300 0 0 1-1.300 1.300H6.800a1.300 1.300 0 0 1-1.300-1.300zM11.500 3v3.500H15"/>',
  downloads: '<path class="sink" d="M10 3.500V12M6.500 8.700 10 12.200l3.500-3.500"/><path d="M4 16h12"/>',
  pictures: '<rect x="3" y="4.500" width="14" height="11" rx="1.8"/><path class="hop" d="m3.500 14 4-4.500 3 3 2-2 4 4"/><path d="M13 7.800h.01"/>',
  music: '<path class="tilt" d="M7.500 14.500V5l8-1.500V13M7.500 14.500a2 2 0 1 1-4 0 2 2 0 0 1 4 0zM15.500 13a2 2 0 1 1-4 0 2 2 0 0 1 4 0z"/>',
  videos: '<rect x="3" y="5" width="14" height="10" rx="1.8"/><path class="grow" d="M8.500 8v4l3.500-2z"/>',
  drive: '<path d="M3 11.500 5.200 5.800a1.200 1.200 0 0 1 1.100-.8h7.400a1.200 1.200 0 0 1 1.100.8L17 11.500V14a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1zM3 11.500h14"/><path class="blink" d="M13.800 13.300h.01"/>',
  removable: '<path class="hop" d="M7 8V3.500h6V8M9 5.700h.01M11 5.700h.01"/><rect x="5.500" y="8" width="9" height="8.500" rx="1.8"/>',
  network: '<circle cx="10" cy="10" r="6.500"/><path class="tilt" d="M3.500 10h13M10 3.500c2.500 2 2.500 11 0 13M10 3.500c-2.500 2-2.500 11 0 13"/>',
  disc: '<circle cx="10" cy="10" r="6.500"/><circle class="grow" cx="10" cy="10" r="2"/>',
  computer: '<rect class="hop" x="4" y="4.500" width="12" height="8.500" rx="1.5"/><path d="M2.500 15.500h15"/>',
  search: '<g class="tilt"><circle cx="8.800" cy="8.800" r="4.700"/><path d="m12.300 12.300 3.900 3.900"/></g>',
  grid: '<rect class="nw" x="4" y="4" width="5" height="5" rx="1.200"/><rect class="ne" x="11" y="4" width="5" height="5" rx="1.200"/><rect class="sw" x="4" y="11" width="5" height="5" rx="1.200"/><rect class="se" x="11" y="11" width="5" height="5" rx="1.200"/>',
  list: '<path class="right" d="M4 5.500h12"/><path d="M4 10h12"/><path class="left" d="M4 14.500h12"/>',
  columns: '<rect x="3" y="4" width="14" height="12" rx="1.800"/><path class="left" d="M7.700 4v12"/><path class="right" d="M12.300 4v12"/>',
  gallery: '<rect class="grow" x="3" y="4" width="14" height="8" rx="1.600"/><path d="M4 15.500h2M9 15.500h2M14 15.500h2"/>',
  sort: '<path class="sink" d="M6 4v12m-2.500-2.500L6 16l2.500-2.500"/><path class="rise" d="M14 16V4m-2.500 2.500L14 4l2.500 2.500"/>',
  share: '<path class="rise" d="M10 12V3.500M7 6.300l3-2.800 3 2.800"/><path d="M6 9H5a.8.8 0 0 0-.8.8v5.900a.8.8 0 0 0 .8.800h10a.8.8 0 0 0 .8-.8V9.800A.8.8 0 0 0 15 9h-1"/>',
  bin: '<path class="lid" d="M4.500 6h11M8 6V4h4v2"/><path d="m6 6 .7 9a1.200 1.200 0 0 0 1.200 1h4.200a1.200 1.200 0 0 0 1.200-1l.7-9"/>',
  minimize: '<path class="sink" d="M5 10.500h10"/>', close: '<path class="turn" d="m5.500 5.500 9 9m0-9-9 9"/>',
  maximize: '<rect class="grow" x="5.200" y="5.200" width="9.600" height="9.600" rx="2"/>',
  restore: '<path class="rise" d="M8 5.500v-.3a1.700 1.700 0 0 1 1.700-1.700h5.100a1.700 1.700 0 0 1 1.700 1.700v5.100a1.700 1.700 0 0 1-1.700 1.700h-.3"/><rect class="sink" x="3.500" y="7.500" width="9" height="9" rx="1.900"/>',
  copy: '<rect class="sink" x="7.500" y="7" width="8.500" height="9.500" rx="1.600"/><path d="M12.500 7V5A1.500 1.500 0 0 0 11 3.500H5.500A1.500 1.500 0 0 0 4 5v6.500A1.500 1.500 0 0 0 5.500 13h2"/>',
  tick: '<path d="m5 10.500 3.300 3.300L15 7"/>', dots: '<path d="M5 10h.01M10 10h.01M15 10h.01"/>',
};
export const icon = (name) => `<svg class="i" viewBox="0 0 20 20" aria-hidden="true">${SHAPES[name]}</svg>`;

/** Po najechaniu przód się uchyla (files.css). */
const FOLDER = `<svg class="fold" viewBox="0 0 64 52" aria-hidden="true"><path class="rear" d="M4 11a6 6 0 0 1 6-6h13.400a6 6 0 0 1 4.400 1.900L32 11.400h22a6 6 0 0 1 6 6V41a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z"/><g class="front"><path class="face" d="M4 20.500a5 5 0 0 1 5-5h46a5 5 0 0 1 5 5V41a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z"/><path class="rim" d="M4.500 20.500A5 5 0 0 1 9 16h46a5 5 0 0 1 4.500 4.500"/></g></svg>`;
const DRIVE = `<svg class="fold" viewBox="0 0 64 52" aria-hidden="true"><path class="rear" d="M13.500 9.500A6 6 0 0 1 19 6h26a6 6 0 0 1 5.500 3.500L60 31H4z"/><path class="face" d="M4 30a3 3 0 0 1 3-3h50a3 3 0 0 1 3 3v10a6 6 0 0 1-6 6H10a6 6 0 0 1-6-6z"/><circle class="lamp" cx="51" cy="36.500" r="2.400"/></svg>`;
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

/** Rysuje plik albo folder w `box`. `large` to miniatura, `small` ikona, w pikselach strony. */
export function paint(box, entry, { large, small }, inComputer = false) {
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
    box.innerHTML = inComputer ? DRIVE : FOLDER;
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
