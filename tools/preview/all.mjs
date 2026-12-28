// Runs the previews, several at once, and says which ones are not fine: node tools/preview/all.mjs [names]
// LANES says how many at once. What a preview printed is kept in .preview/all, also when it was fine.
import fs from "node:fs"; import path from "node:path"; import { spawn } from "node:child_process"; import { pathToFileURL } from "node:url";
const TOGETHER = ["fans", "files-moves", "launchpad", "limits", "accounts", "openbot", "openbot-talk", "openbot-life", "notices", "center-openbot", "calendar", "center-links", "files-clicks", "styles", "island pill", "island popups", "island life", "island rest", "choice", "board", "panel looks", "panel clicks", "quick tiles", "quick mac", "files", "center-window", "center-assistant", "center", "popups", "music looks", "music clicks", "files-found", "files-bin", "files-side", "files-late", "github", "start", "tips", "start-icon", "agent-sign", "update", "weather", "center-weather"];
const ALONE = ["dock", "dock-side", "shift", "center-clicks"]; // they measure movement, so nothing else may slow them down
const LIMIT = 170, OUT = path.resolve(".preview/all"), PORT = Number(process.env.PREVIEW_PORT ?? 9600);
const HARMLESS = /favicon|Autofocus processing was blocked/;

const QUOTED = /'(?:[^'\\]|\\.)*'|"(?:[^"\\]|\\.)*"|`(?:[^`\\]|\\.)*`/g;

/** What pages complained about. A preview prints it as a list that starts a line, alone or after the word “errors” and a name. */
function complaints(text) {
  return [...text.matchAll(/^(?:errors (?:[\w-]+ )?)?\[([^]*?\]$)/gm)].flatMap(([, list]) => {
    const said = (list.match(QUOTED) ?? []).filter((one) => !HARMLESS.test(one)), rest = list.replace(QUOTED, "").replace(/[\s,+\]]/g, "");
    return rest ? [...said, rest] : said;
  });
}

/** Why a preview is not fine; an empty list when it is. */
export function troubles(text, code) {
  const found = text.split("\n").filter((line) => /\bBAD\b|TIME LIMIT/.test(line)).map((line) => line.trim());
  found.push(...complaints(text.replaceAll("\r\n", "\n")).map((one) => `error: ${one}`));
  if (/TIME LIMIT/.test(text)) found.push(`the last thing before it: ${text.split("\n").filter((line) => line.trim() && !/TIME LIMIT/.test(line)).at(-1)?.slice(0, 200) ?? "nothing"}`);
  if (!text.trim()) found.push("it printed nothing");
  if (code !== 0 && !found.length) found.push(`ended with ${code}: ${text.trim().split("\n").slice(-6).join("\n    ")}`);
  return found;
}

function run(name, port) {
  const [file, ...args] = name.split(" "), start = Date.now();
  return new Promise((done) => {
    let text = "";
    const child = spawn(process.execPath, [`tools/preview/${file}.mjs`, ...args], { env: { ...process.env, PREVIEW_PORT: port, PREVIEW_LIMIT: LIMIT, NO_COLOR: "1" } });
    for (const stream of [child.stdout, child.stderr]) stream.setEncoding("utf8").on("data", (part) => (text += part));
    child.on("close", (code) => {
      fs.writeFileSync(path.join(OUT, `${name.replace(" ", "-")}.txt`), text);
      const bad = troubles(text, code);
      console.log(`${bad.length ? "BAD" : "ok "} ${name}, ${Math.round((Date.now() - start) / 1000)} s${bad.map((line) => `\n    ${line}`).join("")}`);
      done(bad.length > 0);
    });
  });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  fs.mkdirSync(OUT, { recursive: true });
  const wanted = process.argv.slice(2), known = [...TOGETHER, ...ALONE];
  const unknown = wanted.filter((name) => !known.some((one) => one.split(" ")[0] === name));
  if (unknown.length) { console.log(`There is no such preview: ${unknown.join(", ")}. There are: ${known.join(", ")}`); process.exit(1); }
  const chosen = (list) => list.filter((name) => !wanted.length || wanted.includes(name.split(" ")[0]));
  const results = [];
  const queue = chosen(TOGETHER);
  await Promise.all(Array.from({ length: Math.max(1, Math.trunc(Number(process.env.LANES)) || 3) }, async (_, lane) => { while (queue.length) results.push(await run(queue.shift(), PORT + lane * 4)); }));
  for (const name of chosen(ALONE)) results.push(await run(name, PORT));
  const bad = results.filter(Boolean).length;
  console.log(bad ? `not fine: ${bad}` : "all previews are fine");
  process.exitCode = bad ? 1 : 0;
}
