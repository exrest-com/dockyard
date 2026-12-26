// node --test tools/notes.test.mjs
import test from "node:test"; import assert from "node:assert/strict"; import fs from "node:fs"; import os from "node:os"; import path from "node:path"; import { execFileSync, spawnSync } from "node:child_process";
import { read, join } from "./notes.mjs";

const TOOL = path.resolve(import.meta.dirname, "notes.mjs");
const both = "- One\n- Two, which is\n  longer\n\n## Po polsku\n\n- Jeden\n- Dwa, czyli\n  dłuższy\n";

const made = [];
test.after(() => { for (const folder of made) fs.rmSync(folder, { recursive: true, force: true, maxRetries: 5 }); });

/** A made-up project with its own git history. */
function project(files) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "dockyard-notes-")); made.push(folder);
  const git = (...args) => execFileSync("git", ["-c", "user.name=a", "-c", "user.email=a@a", "-c", "commit.gpgsign=false", ...args], { cwd: folder, stdio: ["ignore", "pipe", "pipe"], encoding: "utf8" });
  const put = (name, text) => { fs.mkdirSync(path.dirname(path.join(folder, name)), { recursive: true }); fs.writeFileSync(path.join(folder, name), text); };
  git("init", "-q");
  put("changelog.d/README.md", "how to");
  for (const [name, text] of files) { put(name, text); git("add", "-A"); git("commit", "-q", "-m", name); }
  const from = (place, ...args) => { const { status, stdout } = spawnSync(process.execPath, [TOOL, ...args], { cwd: path.join(folder, place), encoding: "utf8" }); return { status, stdout }; }, run = (...args) => from(".", ...args);
  return { git, put, run, from, has: (name) => fs.existsSync(path.join(folder, name)), text: (name) => fs.readFileSync(path.join(folder, name), "utf8") };
}

test("a good file has as many items in both languages", () => {
  const { en, pl, problems } = read(both);
  assert.deepEqual(en, ["- One", "- Two, which is\n  longer"]);
  assert.deepEqual(pl, ["- Jeden", "- Dwa, czyli\n  dłuższy"]);
  assert.deepEqual(problems, []);
});

test("Polish can come later, Windows line ends do not matter", () => {
  assert.deepEqual(read("- One\r\n"), { en: ["- One"], pl: null, problems: [] });
});

test("what is wrong is said", () => {
  for (const text of ["", "just text\n", "# Heading\n- One\n", "- One\n\n## Po polsku\n", "- One\n\n## Po polsku\n- Jeden\n- Dwa\n", "- \n", "- TODO\n"]) assert.notEqual(read(text).problems.length, 0, JSON.stringify(text));
});

test("joined notes can be read again", () => {
  const { en, pl } = read(both), again = read(join(en, pl));
  assert.deepEqual([again.en, again.pl, again.problems], [en, pl, []]);
});

test("collect keeps the order, adds to existing notes and removes the files", () => {
  const p = project([["docs/releases/1.0.0.md", "- Zero\n\n## Po polsku\n\n- Zero\n"], ["changelog.d/z-first.md", "- First\n\n## Po polsku\n\n- Pierwsze\n"], ["changelog.d/a-second.md", "- Second\n\n## Po polsku\n\n- Drugie\n"]]);
  assert.equal(p.run("collect", "1.0.0").status, 0);
  assert.equal(p.text("docs/releases/1.0.0.md"), "- Zero\n- First\n- Second\n\n## Po polsku\n\n- Zero\n- Pierwsze\n- Drugie\n");
  assert.ok(!p.has("changelog.d/z-first.md") && !p.has("changelog.d/a-second.md") && p.has("changelog.d/README.md"));
});

test("collect takes trial versions and nothing stranger", () => {
  const p = project([["changelog.d/one.md", both]]);
  for (const version of ["1.0", "1.0.0-rc", "1.0.0-beta.0", "1.0.0-beta2", "../1.0.0"]) assert.equal(p.run("collect", version).status, 1, version);
  assert.equal(p.run("collect", "1.0.0-beta").status, 0);
  assert.ok(p.has("docs/releases/1.0.0-beta.md"));
});

test("collect touches nothing when a translation is missing", () => {
  const p = project([["changelog.d/one.md", both], ["changelog.d/two.md", "- Two\n"]]);
  const { status, stdout } = p.run("collect", "1.0.0");
  assert.equal(status, 1); assert.match(stdout, /two\.md/);
  assert.ok(p.has("changelog.d/one.md") && p.has("changelog.d/two.md") && !p.has("docs/releases/1.0.0.md"));
});

test("check --since wants a note in the change itself", () => {
  const p = project([["changelog.d/old.md", both], ["src/a.rs", "a"]]);
  assert.equal(p.run("check").status, 0);
  assert.equal(p.run("check", "--since", "HEAD^").status, 1);
  p.put("changelog.d/new.md", "- New\n"); p.git("add", "-A"); p.git("commit", "-q", "-m", "note");
  assert.equal(p.run("check", "--since", "HEAD^").status, 0);
  p.put("changelog.d/new.md", "nonsense\n");
  assert.equal(p.run("check").status, 1);
});

test("a note in a wrong place is not lost quietly", () => {
  for (const name of ["changelog.d/fix/dock.md", "changelog.d/dock.txt"]) {
    const p = project([["changelog.d/old.md", both], [name, both]]);
    for (const args of [["check"], ["check", "--since", "HEAD^"], ["collect", "1.0.0"]]) { const { status, stdout } = p.run(...args); assert.equal(status, 1, `${name} ${args}`); assert.match(stdout, /changelog\.d\/(fix|dock\.txt):/); }
    assert.ok(p.has("changelog.d/old.md") && p.has(name));
  }
});

test("notes of a release need both languages, an introduction is allowed", () => {
  const p = project([["docs/releases/1.0.0.md", "Hello.\n\n- One\n\n## Po polsku\n\nCześć.\n\n- Jeden\n"]]);
  assert.equal(p.run("check").status, 0);
  for (const text of ["- One\n", "- One\n\n## Po polsku\n", "## Po polsku\n\n- Jeden\n"]) { p.put("docs/releases/1.1.0.md", text); assert.equal(p.run("check").status, 1, JSON.stringify(text)); }
});

test("collect does not add to a version that is already out", () => {
  const p = project([["changelog.d/one.md", both]]); p.git("tag", "v1.0.0");
  assert.equal(p.run("collect", "1.0.0").status, 1); assert.ok(p.has("changelog.d/one.md"));
  assert.equal(p.run("collect", "1.1.0").status, 0);
});

test("it works from any folder of the project", () => {
  const p = project([["src/a.rs", "a"], ["changelog.d/bad.md", "nonsense\n"]]);
  assert.equal(p.from("src", "check").status, 1);
});
