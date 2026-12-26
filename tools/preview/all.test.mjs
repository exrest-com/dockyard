// node --test tools/preview/all.test.mjs
import test from "node:test"; import assert from "node:assert/strict";
import { troubles } from "./all.mjs";
test("a quiet preview is fine", () => {
  for (const text of ["ok  one\n[]\n", "errors panel-0 []\nok  two\nerrors bar []\n", "clicks [\"a\",1]\nraised [[30,20]]\n[]\n", `errors ["Autofocus processing was blocked because"]\n`, "ok  one\nerrors []\n", "1 {\"menu\":[],\"cut\":[]}\n[]\n", "ok\n[\n  'Autofocus processing was blocked because … http://127.0.0.1:9748/search.html'\n]\n"]) assert.deepEqual(troubles(text, 0), [], text);
});
test("trouble is seen", () => {
  for (const [text, code] of [["ok  one\nBAD  two [1]\n[]\n", 0], ["ok\nTIME LIMIT\n", 1], ["ok\n[ 'TypeError: x is not a function' ]\n", 0], ["ok\nerrors [\n  'TypeError: x'\n]\n", 0], ["SyntaxError: nope\n", 1], ["", 1],
    ["ok\n[\n  'Autofocus processing was blocked',\n  'TypeError: x'\n]\n", 0],
    ["[ 'TypeError: early' ]\nok\n[]\n", 0], ["errors bar [ 'TypeError: x' ]\nok\n", 0], [`errors ["Autofocus processing was blocked","TypeError: x"]\n`, 0], ["[ 'TypeError: x\\n' +\n    '    at a.js' ]\n[]\n", 0], ["[ undefined ]\n", 0],
    ["", 0], ["ok  one\n[]\n", null]]) assert.notEqual(troubles(text, code).length, 0, JSON.stringify(text));
});
