import test from "node:test"; import assert from "node:assert/strict"; import { known, wanted } from "./looks.mjs";

test("what to draw", () => {
  const all = known(["files.rs", "assistant.json", "center.rs", "readme.rs", "desk"]);
  assert.deepEqual(all, ["center", "files"]);
  assert.deepEqual(wanted([], all), [{ name: "center", only: [] }, { name: "files", only: [] }]);
  assert.deepEqual(wanted(["files:fm-dark:fm-over"], all), [{ name: "files", only: ["fm-dark", "fm-over"] }]);
  assert.throws(() => wanted(["bar"], all), /there is no bar; there are: center, files/);
});
