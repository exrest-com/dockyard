/** Kod, różnice i logi: numerowane wiersze z lekkim kolorowaniem. */
import { el } from "./common.js";
import { t } from "./words.js";

/** Więcej niż tyle wierszy różnicy naraz spowalnia okienko; reszta czeka na kliknięcie. */
const OPEN = 700;
/** Tyle znaków zajmuje okienko tak samo długo jak jeden wiersz. */
const ROW = 200;
/** Dłuższe pliki zostają bez kolorów. */
const COLORED = 200_000;

const WORDS = {
  code: "abstract as async await bool boolean break case catch char class const continue crate debugger def default defer delete do double dyn elif else enum except export extends extern false final finally float fn for from func function global go goto if impl implements import in instanceof int interface is lambda let long loop match mod module mut namespace new nil None not null of or and package pass private protected pub public raise readonly ref return select self Self short signed static str string struct super switch this throw throws trait true True False try type typeof undefined union unsafe unsigned use using var virtual void volatile where while with yield".split(" "),
  sql: "select from where insert into update delete set values create table alter drop index primary key foreign references not null default and or on join left right inner outer group by order having limit offset as distinct union all case when then else end begin commit rollback if exists returning constraint unique check view trigger function grant".split(" "),
};
const HASH = "py,rb,sh,bash,zsh,ps1,psm1,yml,yaml,toml,ini,cfg,conf,env,dockerfile,makefile,gitignore,editorconfig,properties,r,pl,tf".split(",");
const MARKED = "html,htm,xml,svg,vue,svelte,xaml,csproj".split(",");
const PLAIN = "txt,md,markdown,csv,tsv,log,lock,license".split(",");

/** Jak kolorować plik o tej nazwie; `null` zostawia zwykły tekst. */
export function language(path) {
  const file = path.split("/").at(-1).toLowerCase();
  const end = file.split(".").at(-1);
  if (PLAIN.includes(end)) return null;
  // To cudze pliki: napis bez końca nie może kazać szukać go od nowa od każdego cudzysłowu. Pojedynczy bywa
  // też apostrofem i nie koloruje wtedy reszty wiersza, więc zamiast tego ma ograniczoną długość. W Ruście
  // zaczyna też nazwy takie jak 'static, więc tam liczy się tylko pojedynczy znak.
  const single = end === "rs" ? String.raw`'(?:\\.[^'\n]{0,8}|[^'\\\n])'` : String.raw`'(?:\\.|[^'\\\n]){0,400}'`;
  const strings = String.raw`"(?:\\.|[^"\\\n])*"?|${single}`;
  if (MARKED.includes(end)) return { rule: new RegExp(String.raw`(<!--[^]*?(?:-->|$))|("[^"\n]*")|(</?[\w:-]+|/?>)`, "g"), words: null };
  if (end === "sql") return { rule: new RegExp(String.raw`(--[^\n]*|/\*[^]*?(?:\*/|$))|('(?:''|[^'])*')|\b(\d[\w.]*)|([A-Za-z_]\w*)`, "g"), words: new Set(WORDS.sql), low: true };
  const [note, long] = HASH.includes(end) ? [String.raw`#[^\n]*`, ""] : [String.raw`//[^\n]*|/\*[^]*?(?:\*/|$)`, "|`(?:\\\\[^]|[^`\\\\])*`?"];
  return { rule: new RegExp(String.raw`(${note})|(${strings}${long})|\b(\d[\w.]*)|([A-Za-z_]\w*)`, "g"), words: new Set(WORDS.code) };
}

const KINDS = ["note", "word-text", "word-number", "word-key"];

/** Tekst z kolorami jako węzły; niczego nie wstawiamy jako HTML. */
export function colored(text, how) {
  if (!how || text.length > COLORED) return [text];
  const nodes = [];
  let at = 0;
  for (const found of text.matchAll(how.rule)) {
    let kind = found.slice(1).findIndex((part) => part !== undefined);
    if (how.words === null && kind === 2) kind = 3;
    else if (kind === 3 && !how.words.has(how.low ? found[0].toLowerCase() : found[0])) continue;
    if (found.index > at) nodes.push(text.slice(at, found.index));
    nodes.push(el("span", KINDS[kind], { textContent: found[0] }));
    at = found.index + found[0].length;
  }
  if (at < text.length) nodes.push(text.slice(at));
  return nodes;
}

export function source(text, path) {
  const lines = text.replace(/\n$/, "").split("\n").length;
  const box = el("div", "source");
  const numbers = el("pre", "numbers", { textContent: Array.from({ length: lines }, (_, i) => i + 1).join("\n") });
  numbers.setAttribute("aria-hidden", "true");
  const code = el("pre", "code", { tabIndex: 0 });
  code.append(...colored(text, language(path)));
  box.append(numbers, code);
  return box;
}

/** Wiersze różnicy: { kind: "" | "add" | "del" | "part", old, now, text }. */
export function lines(patch) {
  const found = [];
  let [old, now] = [0, 0];
  for (const line of patch.split("\n")) {
    const part = line.match(/^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@ ?(.*)$/);
    if (part) {
      [old, now] = [Number(part[1]), Number(part[2])];
      found.push({ kind: "part", old: "", now: "", text: part[3] });
    } else if (line.startsWith("+")) found.push({ kind: "add", old: "", now: now++, text: line.slice(1) });
    else if (line.startsWith("-")) found.push({ kind: "del", old: old++, now: "", text: line.slice(1) });
    else if (!line.startsWith("\\")) found.push({ kind: "", old: old++, now: now++, text: line.slice(1) });
  }
  return found;
}

function patchBody(file) {
  if (!file.patch) return el("p", "quiet", { textContent: file.kind === "renamed" ? t("Zmieniła się tylko nazwa.", "Only the name changed.") : t("Tej zmiany GitHub nie pokazuje jako tekst (plik binarny albo bardzo duży).", "GitHub does not show this change as text (a binary file or a very large one).") });
  const how = file.patch.length > COLORED ? null : language(file.path);
  const box = el("div", "diff");
  const inner = el("div", "");
  for (const { kind, old, now, text } of lines(file.patch)) {
    const row = el("div", kind);
    const code = el("span", "");
    code.append(...(kind === "part" ? [text || "…"] : colored(text, how)));
    row.append(el("i", "", { textContent: old }), el("i", "", { textContent: now }), code);
    inner.append(row);
  }
  box.append(inner);
  return box;
}

const KIND = { added: t("nowy", "new"), removed: t("usunięty", "removed"), renamed: t("nowa nazwa", "renamed") };

/** Pliki ze zmianami. Rozwinięte są pierwsze, a treść powstaje dopiero przy rozwinięciu. */
export function changes(files, open) {
  let shown = 0;
  return files.map((file) => {
    const size = file.patch ? file.patch.split("\n").length + file.patch.length / ROW : 1;
    const box = el("details", "file");
    const head = el("summary", "");
    const name = el("span", "path", { textContent: file.was ? `${file.was} → ${file.path}` : file.path, title: file.path });
    head.append(name);
    if (KIND[file.kind]) head.append(el("span", "chip", { textContent: KIND[file.kind] }));
    head.append(el("b", "plus", { textContent: `+${file.added}` }), el("b", "minus", { textContent: `−${file.removed}` }));
    if (open && file.kind !== "removed") {
      const whole = el("button", "whole", { textContent: t("Cały plik", "Whole file") });
      whole.addEventListener("click", (event) => {
        event.preventDefault();
        open(file.path);
      });
      head.append(whole);
    }
    box.append(head);
    box.addEventListener("toggle", () => box.open && box.childElementCount === 1 && box.append(patchBody(file)));
    if (shown + size <= OPEN) box.open = true;
    shown += size;
    return box;
  });
}

/** Log testu. Wiersze z błędem wyróżnia już GitHub znacznikiem `##[error]`. */
export function log(text) {
  const box = el("pre", "log", { tabIndex: 0 });
  for (const line of text.split("\n")) {
    const mark = line.match(/^##\[(\w+)\](.*)$/);
    if (mark?.[1] === "endgroup") continue;
    box.append(el("span", mark ? { error: "bad", warning: "warn", group: "head", section: "head" }[mark[1]] ?? "" : "", { textContent: `${mark ? mark[2] : line}\n` }));
  }
  return box;
}
