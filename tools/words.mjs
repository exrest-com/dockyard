// Finds texts that exist only in Polish. Every text a person sees needs both languages, next to each other:
//   pages:   t("Zamknij", "Close"), plural(3, ["plik", …], ["file", …]), and in HTML data-en, data-en-title, data-en-aria-label, data-en-placeholder
//   program: say!("Zapisano {name}", "Saved {name}"), pick("Zamknij", "Close"), plural(…)
//   node tools/words.mjs [files]     all of ui, src and crates without names
// What is not meant for people (messages for the log, texts the program looks for) is skipped: eprintln!, tests, and lines or blocks marked
// with a comment "bez tłumaczenia", "bez tłumaczenia od tego miejsca" and "bez tłumaczenia do tego miejsca".
import fs from "node:fs"; import path from "node:path"; import { execFileSync } from "node:child_process"; import { pathToFileURL } from "node:url";

// „ is a Polish quotation mark: English ones look like “this”.
const LETTERS = /[„ąćęłńóśźżĄĆĘŁŃÓŚŹŻ]/;
const WORDS = /(?<![\w-])(nie|jest|dla|przez|okno|okna|okien|brak|teraz|zamknij|zapisz|anuluj|kopiuj|wybierz|szukaj|pobierz|dodaj|nowy|nowa|nowe|wszystko|wszystkie|jeszcze|tylko|kliknij|pliki|plik|pasek|wersja|dysk|kosz|pogoda|muzyka|gotowe|sprawdzam|czekaj|widoczny|ustawienia|asystent|wentylatory|wentylator|kalendarz|otwieram|zamykam|szukam|klikam|czytam|czekam|puszczam|zmieniam|naciskam|cofnij|wolne|wyniki|zaznaczono|temperatura|temperatury|obroty|karta|procesora|mikrofon|aplikacja|nieznana|inna|inny|pobieranie|szkic|poprawy|punkt|punkty|najmniej|zasilania)(?![\w-])/i;
const polish = (text) => LETTERS.test(text) || WORDS.test(text);

/** Every string of the source with its place, and the source with strings and comments blanked, so that brackets can be counted. */
export function strings(source, rust) {
  const found = [], bare = [...source]; let at = 0;
  const blank = (from, to) => { for (let i = from; i < to; i++) if (bare[i] !== "\n") bare[i] = " "; };
  const code = (end) => { // reads code up to `end`, or to the end of the file
    let depth = 0;
    while (at < source.length) {
      const c = source[at], two = source.slice(at, at + 2);
      if (two === "//") { const stop = source.indexOf("\n", at); const to = stop < 0 ? source.length : stop; blank(at, to); at = to; continue; }
      if (two === "/*") { const stop = source.indexOf("*/", at + 2); const to = stop < 0 ? source.length : stop + 2; blank(at, to); at = to; continue; }
      if (rust) {
        const raw = /^b?r(#*)"/.exec(source.slice(at, at + 12));
        if (raw && !/[\w]/.test(source[at - 1] ?? "")) { const close = source.indexOf(`"${raw[1]}`, at + raw[0].length); const to = close + 1 + raw[1].length; found.push({ at, text: source.slice(at + raw[0].length, close) }); blank(at, to); at = to; continue; }
        const letter = /^'(\\.[^']*|[^\\'])'/u.exec(source.slice(at, at + 12)); if (letter) { blank(at, at + letter[0].length); at += letter[0].length; continue; }
      } else if (c === "/" && /[=(,:[!&|?{};>]\s*$|\breturn\s*$|^\s*$/.test(source.slice(Math.max(0, at - 20), at))) { // a regular expression
        const regex = /^\/(?:[^\\/[\n]|\\.|\[(?:[^\]\\\n]|\\.)*\])+\/\w*/.exec(source.slice(at)); if (regex) { blank(at, at + regex[0].length); at += regex[0].length; continue; }
      }
      if (c === '"' || (!rust && c === "'")) { const from = at++; while (at < source.length && source[at] !== c) at += source[at] === "\\" ? 2 : 1; at++; found.push({ at: from, text: source.slice(from + 1, at - 1) }); blank(from, at); continue; }
      if (!rust && c === "`") { template(); continue; }
      if (c === "{") depth++;
      if (c === "}") { if (end && !depth) return; depth--; }
      at++;
    }
  };
  const template = () => {
    const from = at++; let text = ""; blank(from, at);
    while (at < source.length && source[at] !== "`") {
      if (source.slice(at, at + 2) === "${") { blank(at, at + 2); at += 2; code(true); blank(at, at + 1); at++; text += "…"; continue; }
      const step = source[at] === "\\" ? 2 : 1; text += source.slice(at, at + step); blank(at, at + step); at += step;
    }
    blank(at, at + 1); at++; found.push({ at: from, text });
  };
  code(false);
  return { found, bare: bare.join("") };
}

/** Where the Polish side of each pair is. In `plural` it is the second value. */
function covered(bare, rust) {
  const ranges = [], calls = rust ? /(?<![\w.])(?:words::)?(say!|pick|plural)\s*\(/g : /(?<![\w.$])(t|plural|count)\(/g;
  for (const call of bare.matchAll(calls)) {
    const from = call.index + call[0].length, commas = []; let depth = 0, at = from;
    for (; at < bare.length; at++) {
      if ("([{".includes(bare[at])) depth++;
      else if (")]}".includes(bare[at])) { if (!depth) break; depth--; } else if (bare[at] === "," && !depth) commas.push(at);
    }
    // count(3, "plik", "pliki", "plików", ["file", "files"]) comes from ui/changes.js
    const [start, end] = call[1] === "plural" ? [commas[0], commas[1]] : call[1] === "count" ? [commas[0], commas[3]] : [from, commas[0]];
    if (end) ranges.push([start, end]);
  }
  if (rust) for (const call of bare.matchAll(/\b(eprintln!|assert(?:_eq|_ne)?!|debug_assert!|panic!|unreachable!|expect|w!)\s*\(/g)) {
    let depth = 0, at = call.index + call[0].length; for (; at < bare.length && (depth || bare[at] !== ")"); at++) depth += "([{".includes(bare[at]) ? 1 : ")]}".includes(bare[at]) ? -1 : 0;
    ranges.push([call.index, at]);
  }
  return ranges;
}

function skipped(lines) {
  let on = false;
  return lines.map((line) => { if (/bez tłumaczenia od tego miejsca/i.test(line)) on = true; const now = on || line.includes("bez tłumaczenia"); if (line.includes("bez tłumaczenia do tego miejsca")) on = false; return now; });
}

export function missing(name, text) {
  let source = text.replaceAll("\r\n", "\n");
  const skip = skipped(source.split("\n")), line = (at) => source.slice(0, at).split("\n").length, out = [];
  const say = (at, what) => { if (!skip[line(at) - 1]) out.push({ line: line(at), text: what.trim().replace(/\s+/g, " ").slice(0, 120) }); };
  if (name.endsWith(".html")) {
    source = source.replace(/<!--[^]*?-->|<style>[^]*?<\/style>|<script[^]*?<\/script>/g, (all) => all.replace(/[^\n]/g, " "));
    for (const tag of source.matchAll(/<(\w+)([^>]*)>([^<]*)/g)) {
      const [, , marks, inside] = tag;
      if (polish(inside) && !/\sdata-en=/.test(marks)) say(tag.index, inside);
      for (const mark of ["title", "aria-label", "placeholder"]) { const [, value] = new RegExp(`\\s${mark}="([^"]*)"`).exec(marks) ?? []; if (value && polish(value) && !marks.includes(`data-en-${mark}=`)) say(tag.index, `${mark}: ${value}`); }
    }
    return out;
  }
  const rust = name.endsWith(".rs");
  if (rust) source = source.replace(/#\[cfg\(test\)\]\s*(?:pub )?mod \w+ \{[^]*$/, "");
  const { found, bare } = strings(source, rust), ranges = covered(bare, rust);
  for (const { at, text } of found) if (polish(text) && !ranges.some(([from, to]) => at >= from && at < to)) say(at, text);
  return out;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.chdir(path.resolve(import.meta.dirname, ".."));
  const all = () => execFileSync("git", ["ls-files", "--cached", "--others", "--exclude-standard", "ui", "src", "crates"], { encoding: "utf8" }).split("\n");
  const files = (process.argv.length > 2 ? process.argv.slice(2) : all()).filter((name) => /\.(js|html|rs)$/.test(name) && !/\/(tests|examples)\/|\/tests?\.rs$|\/trial\.rs$|\/fake\.rs$|desktop\/src\/(live|engine\/scenes)\.rs$/.test(name) && fs.existsSync(name));
  let count = 0;
  for (const name of files) for (const { line, text } of missing(name, fs.readFileSync(name, "utf8"))) { console.log(`${name}:${line}: ${text}`); count++; }
  console.log(count ? `only in Polish: ${count}` : `both languages are everywhere, files: ${files.length}`);
  process.exitCode = count ? 1 : 0;
}
