// Release notes. Every change brings its own file in changelog.d, so two changes never touch the same lines.
//   node tools/notes.mjs check                  are the files written properly
//   node tools/notes.mjs check --since <commit> and does the change since then bring one
//   node tools/notes.mjs collect 0.3.0          move them all into docs/releases/0.3.0.md, right before a release
import fs from "node:fs"; import path from "node:path"; import { execFileSync } from "node:child_process"; import { pathToFileURL } from "node:url";
const FOLDER = "changelog.d", RELEASES = "docs/releases", POLISH = "## Po polsku"; // src/update.rs looks for the same heading
const git = (...args) => execFileSync("git", args, { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] }).trim();

/** Items of one language, each with its further lines. */
function items(lines, where, problems) {
  const found = [];
  for (const line of lines) {
    if (!line.trim()) continue;
    if (line.startsWith("- ")) found.push(line.trimEnd());
    else if (line.startsWith("  ") && found.length) found[found.length - 1] += `\n${line.trimEnd()}`;
    else problems.push(`${where}: this line is not an item starting with "- ": ${line}`);
  }
  if (!found.length) problems.push(`${where}: there are no items`);
  for (const item of found) if (/^-\s*(TODO|TBD|\.{3}|…)?\s*$/i.test(item)) problems.push(`${where}: an item without text`);
  return found;
}

/** `pl` is null when nobody has translated the file yet. */
export function read(text) {
  const lines = text.replaceAll("\r\n", "\n").split("\n"), at = lines.findIndex((line) => line.trim() === POLISH), problems = [];
  const en = items(at < 0 ? lines : lines.slice(0, at), "English", problems);
  const pl = at < 0 ? null : items(lines.slice(at + 1), "Polish", problems);
  if (pl && pl.length !== en.length) problems.push(`${en.length} items in English and ${pl.length} in Polish`);
  return { en, pl, problems };
}

export const join = (en, pl) => `${en.join("\n")}\n\n${POLISH}\n\n${pl.join("\n")}\n`;

/** Anything else in the folder: nobody would ever collect it. */
const strays = () => (fs.existsSync(FOLDER) ? fs.readdirSync(FOLDER, { withFileTypes: true }) : []).filter((one) => !one.isFile() || !one.name.endsWith(".md"))
  .map(({ name }) => `${FOLDER}/${name}: only .md files directly in ${FOLDER} count, so write "-" instead of "/" in the name`);

/** Finished notes may have an introduction, so only the presence of both languages is checked. The same as in src/update.rs and tools/release.ps1. */
const unfinished = () => (fs.existsSync(RELEASES) ? fs.readdirSync(RELEASES) : [])
  .filter((name) => { const [en, ...pl] = fs.readFileSync(`${RELEASES}/${name}`, "utf8").split(/^## Po polsku\s*$/m); return !en.trim() || !pl.join("").trim(); })
  .map((name) => `${RELEASES}/${name}: it needs notes in English, then the heading "${POLISH}" and notes in Polish`);

/** Files in the order in which their changes came to main. New ones, not committed yet, go last. */
function waiting() {
  if (!fs.existsSync(FOLDER)) return [];
  const history = git("log", "--reverse", "--diff-filter=A", "--name-only", "--format=", "--", FOLDER).split("\n");
  const came = (file) => { const at = history.lastIndexOf(file); return at < 0 ? Infinity : at; };
  return fs.readdirSync(FOLDER).filter((name) => name.endsWith(".md") && name !== "README.md")
    .map((name) => ({ file: `${FOLDER}/${name}`, came: came(`${FOLDER}/${name}`), ...read(fs.readFileSync(`${FOLDER}/${name}`, "utf8")) }))
    .sort((a, b) => (a.came === b.came ? 0 : a.came - b.came));
}

function stop(...lines) { for (const line of lines) console.log(line); process.exit(1); }

function check(since) {
  const files = waiting(), wrong = [...strays(), ...unfinished(), ...files.flatMap(({ file, problems }) => problems.map((problem) => `${file}: ${problem}`))];
  if (wrong.length) stop(...wrong, `The format is in ${FOLDER}/README.md.`);
  if (since) {
    const changed = git("diff", "--name-only", "--diff-filter=ACMR", since, "HEAD").split("\n");
    if (!changed.some((name) => (name.startsWith(`${FOLDER}/`) && name !== `${FOLDER}/README.md`) || name.startsWith(`${RELEASES}/`)))
      stop(`This change has no release note. Describe it in ${FOLDER}/<branch>.md, or ask for the no-changelog label if nobody using Dockyard will notice it.`);
  }
  console.log(`release notes are fine, files waiting: ${files.length}`);
  for (const { file } of files.filter(({ pl }) => !pl)) console.log(`without a Polish part yet: ${file}`);
}

function collect(version) {
  if (!/^\d+\.\d+\.\d+(-beta(\.[1-9]\d*)?)?$/.test(version ?? "")) stop("The version has to look like this: 0.3.0, 0.3.0-beta or 0.3.0-beta.2");
  if (git("tag", "--list", `v${version}`)) stop(`${version} is already out. Give the number of the next release.`);
  const files = waiting(), target = `${RELEASES}/${version}.md`, lost = strays();
  if (lost.length) stop(...lost);
  if (!files.length) stop(`There is nothing in ${FOLDER}.`);
  const parts = [...(fs.existsSync(target) ? [{ file: target, ...read(fs.readFileSync(target, "utf8")) }] : []), ...files];
  const wrong = parts.flatMap(({ file, pl, problems }) => [...problems, ...(pl ? [] : ["the Polish part is missing"])].map((problem) => `${file}: ${problem}`));
  if (wrong.length) stop(...wrong);
  fs.mkdirSync(path.dirname(target), { recursive: true });
  fs.writeFileSync(target, join(parts.flatMap(({ en }) => en), parts.flatMap(({ pl }) => pl)));
  for (const { file } of files) fs.rmSync(file);
  console.log(`${target}: ${files.length} files moved. Read it once more as a whole before the release.`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.chdir(git("rev-parse", "--show-toplevel"));
  const [what, ...rest] = process.argv.slice(2);
  if (what === "check") check(rest[0] === "--since" ? rest[1] ?? stop("--since needs a commit") : null);
  else if (what === "collect") collect(rest[0]);
  else stop("node tools/notes.mjs check [--since <commit>] | collect <version>");
}
