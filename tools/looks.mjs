// Pictures of everything Dockyard draws, made without a window and without starting it. The data in them is made up.
//   node tools/looks.mjs                      all of them, in .preview/looks
//   node tools/looks.mjs files center:dark    only these; after the colon, only pictures whose names start like this
//   PREVIEW_LANG=en node tools/looks.mjs      with English texts
// Every name is an example in crates/face/examples. Whether views do what they should is checked by `cargo test --workspace`; these are for looking.
import fs from "node:fs"; import path from "node:path"; import { spawn, execFileSync } from "node:child_process"; import { pathToFileURL } from "node:url";

/** What to draw: the name of an example and, if given, how its pictures start. */
export function wanted(asked, all) {
  const list = asked.length ? asked.map((one) => { const [name, ...only] = one.split(":"); return { name, only }; }) : all.map((name) => ({ name, only: [] }));
  const unknown = list.filter(({ name }) => !all.includes(name)).map(({ name }) => name);
  if (unknown.length) throw new Error(`there is no ${unknown.join(", ")}; there are: ${all.join(", ")}`);
  return list;
}

/** A picture for the README is made on request only. */
export const known = (files) => files.filter((name) => name.endsWith(".rs")).map((name) => name.slice(0, -3)).filter((name) => name !== "readme").sort();

function draw({ name, only }, folder) {
  return new Promise((done) => {
    const out = path.join(folder, name); fs.mkdirSync(out, { recursive: true });
    const run = spawn("cargo", ["run", "-q", "-p", "face", "--example", name, "--", out, ...only]); let said = "";
    for (const stream of [run.stdout, run.stderr]) stream.on("data", (text) => { said += text; });
    run.on("close", (code) => { console.log(code ? `BAD ${name}\n${said}` : `${name}: ${fs.readdirSync(out).filter((file) => file.endsWith(".png")).length} pictures`); done(!code); });
  });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.chdir(path.resolve(import.meta.dirname, ".."));
  const list = wanted(process.argv.slice(2), known(fs.readdirSync("crates/face/examples"))), folder = path.resolve(".preview/looks");
  execFileSync("cargo", ["build", "-q", "-p", "face", "--examples"], { stdio: "inherit" }); // once, so that they do not wait for each other
  let good = true; const next = async () => { for (let one; (one = list.shift()); ) good = (await draw(one, folder)) && good; };
  await Promise.all(Array.from({ length: Number(process.env.LANES ?? 4) }, next));
  console.log(good ? `all in ${folder}` : "something went wrong"); process.exitCode = good ? 0 : 1;
}
