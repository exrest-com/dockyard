// Finds texts that exist only in Polish. Every text a person sees needs both languages, next to each other:
//   say!("Zapisano {name}", "Saved {name}"), pick("Zamknij", "Close"), plural(3, ["plik", …], ["file", …])
//   node tools/words.mjs [files]     all of src and crates without names
// What is not meant for people (messages for the log, texts the program looks for) is skipped: eprintln!, tests, and lines or blocks marked
// with a comment "bez tłumaczenia", "bez tłumaczenia od tego miejsca" and "bez tłumaczenia do tego miejsca".
// In the views (crates/face) elements have names that nobody sees, such as "szkło paska". They start with a small letter and have no punctuation,
// so there a text like this is taken for a name.
import fs from "node:fs"; import path from "node:path"; import { execFileSync } from "node:child_process"; import { pathToFileURL } from "node:url";

// „ is a Polish quotation mark: English ones look like “this”.
const LETTERS = /[„ąćęłńóśźżĄĆĘŁŃÓŚŹŻ]/;
const WORDS = /(?<![\w-])(nie|jest|dla|przez|okno|okna|okien|brak|teraz|zamknij|zapisz|anuluj|kopiuj|wybierz|szukaj|pobierz|dodaj|nowy|nowa|nowe|wszystko|wszystkie|jeszcze|tylko|kliknij|pliki|plik|pasek|wersja|dysk|kosz|pogoda|muzyka|gotowe|sprawdzam|czekaj|widoczny|ustawienia|asystent|wentylatory|wentylator|kalendarz|otwieram|zamykam|szukam|klikam|czytam|czekam|puszczam|zmieniam|naciskam|cofnij|wolne|wyniki|zaznaczono|temperatura|temperatury|obroty|karta|procesora|mikrofon|aplikacja|nieznana|inna|inny|pobieranie|szkic|poprawy|punkt|punkty|najmniej|zasilania)(?![\w-])/i;
const polish = (text) => LETTERS.test(text) || WORDS.test(text);

/** Every string of the source with its place, and the source with strings and comments blanked, so that brackets can be counted. */
export function strings(source) {
  const found = [], bare = [...source]; let at = 0;
  const blank = (from, to) => { for (let i = from; i < to; i++) if (bare[i] !== "\n") bare[i] = " "; };
  while (at < source.length) {
    const c = source[at], two = source.slice(at, at + 2);
    if (two === "//") { const stop = source.indexOf("\n", at); const to = stop < 0 ? source.length : stop; blank(at, to); at = to; continue; }
    if (two === "/*") { const stop = source.indexOf("*/", at + 2); const to = stop < 0 ? source.length : stop + 2; blank(at, to); at = to; continue; }
    const raw = /^b?r(#*)"/.exec(source.slice(at, at + 12));
    if (raw && !/[\w]/.test(source[at - 1] ?? "")) { const close = source.indexOf(`"${raw[1]}`, at + raw[0].length); const to = close + 1 + raw[1].length; found.push({ at, text: source.slice(at + raw[0].length, close) }); blank(at, to); at = to; continue; }
    const letter = /^'(\\.[^']*|[^\\'])'/u.exec(source.slice(at, at + 12)); if (letter) { blank(at, at + letter[0].length); at += letter[0].length; continue; }
    if (c === '"') { const from = at++; while (at < source.length && source[at] !== c) at += source[at] === "\\" ? 2 : 1; at++; found.push({ at: from, text: source.slice(from + 1, at - 1) }); blank(from, at); continue; }
    at++;
  }
  return { found, bare: bare.join("") };
}

/** Where the Polish side of each pair is. In `plural` and `count` it is the second value. */
function covered(bare) {
  const ranges = [];
  for (const call of bare.matchAll(/(?<![\w.])(?:words::)?(say!|pick|plural|count)\s*\(/g)) {
    const from = call.index + call[0].length, commas = []; let depth = 0, at = from;
    for (; at < bare.length; at++) {
      if ("([{".includes(bare[at])) depth++;
      else if (")]}".includes(bare[at])) { if (!depth) break; depth--; } else if (bare[at] === "," && !depth) commas.push(at);
    }
    const [start, end] = ["plural", "count"].includes(call[1]) ? [commas[0], commas[1]] : [from, commas[0]];
    if (end) ranges.push([start, end]);
  }
  for (const call of bare.matchAll(/\b(eprintln!|assert(?:_eq|_ne)?!|debug_assert!|panic!|unreachable!|expect|w!)\s*\(/g)) {
    let depth = 0, at = call.index + call[0].length; for (; at < bare.length && (depth || bare[at] !== ")"); at++) depth += "([{".includes(bare[at]) ? 1 : ")]}".includes(bare[at]) ? -1 : 0;
    ranges.push([call.index, at]);
  }
  return ranges;
}

function skipped(lines) {
  let on = false;
  return lines.map((line) => { if (/bez tłumaczenia od tego miejsca/i.test(line)) on = true; const now = on || line.includes("bez tłumaczenia"); if (line.includes("bez tłumaczenia do tego miejsca")) on = false; return now; });
}

const NAME = /^\p{Ll}[^.,:;!?…„”]*$/u;

export function missing(text, named = false) {
  let source = text.replaceAll("\r\n", "\n");
  const skip = skipped(source.split("\n")), line = (at) => source.slice(0, at).split("\n").length, out = [];
  const say = (at, what) => { if (!skip[line(at) - 1]) out.push({ line: line(at), text: what.trim().replace(/\s+/g, " ").slice(0, 120) }); };
  source = source.replace(/#\[cfg\(test\)\]\s*(?:pub )?mod \w+ \{[^]*$/, "");
  const { found, bare } = strings(source), ranges = covered(bare);
  for (const { at, text } of found) if (polish(text) && !(named && NAME.test(text)) && !ranges.some(([from, to]) => at >= from && at < to)) say(at, text);
  return out;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.chdir(path.resolve(import.meta.dirname, ".."));
  const all = () => execFileSync("git", ["ls-files", "--cached", "--others", "--exclude-standard", "src", "crates"], { encoding: "utf8" }).split("\n");
  const files = (process.argv.length > 2 ? process.argv.slice(2) : all()).filter((name) => name.endsWith(".rs") && !/\/(tests|examples|trial)\/|\/tests?\.rs$|\/trial\.rs$|\/fake\.rs$|desktop\/src\/(live|engine\/scenes)\.rs$/.test(name) && fs.existsSync(name));
  let count = 0;
  for (const name of files) for (const { line, text } of missing(fs.readFileSync(name, "utf8"), name.startsWith("crates/face/"))) { console.log(`${name}:${line}: ${text}`); count++; }
  console.log(count ? `only in Polish: ${count}` : `both languages are everywhere, files: ${files.length}`);
  process.exitCode = count ? 1 : 0;
}
