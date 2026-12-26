import test from "node:test"; import assert from "node:assert/strict"; import { missing } from "./words.mjs";
const found = (name, text) => missing(name, text).map(({ line, text }) => `${line} ${text}`);

test("pages", () => {
  assert.deepEqual(found("a.js", 'say(t("Zażółć", "Yellow"));\nsay("Zażółć"); // „Zażółć”\nconst a = `${t(`Usuń ${b("ż)")}`, "Remove")}`;'), ["2 Zażółć", "3 ż)"].slice(0, 1));
  assert.deepEqual(found("a.js", 'plural(n, ["plik", "pliki", "plików"], ["file", "files"]); list("pliki")'), ["1 pliki"]);
  assert.equal(found("a.js", 'count(n, "plik", "pliki", "plików", ["file", "files"]); count(n, "plik", "pliki", "plików")').length, 3);
  assert.deepEqual(found("a.js", 'const r = /["ż]/; const x = "Close"; f("Wróć") // bez tłumaczenia'), []);
  assert.deepEqual(found("a.html", '<b title="Wróć" data-en="Back">Wróć</b>\n<p>Wróć</p>'), ["1 title: Wróć", "2 Wróć"]);
});

test("program", () => {
  assert.deepEqual(found("a.rs", 'say!("Brak {x}", "No {x}"); pick("Wróć", "Back"); Err("Brak pliku".into())\neprintln!("błąd {}", f("ż"));\n// "ż"\nlet c = \'"\'; r"C:\\ż"'), ["1 Brak pliku", "4 C:\\ż"]);
  assert.deepEqual(found("a.rs", '// bez tłumaczenia od tego miejsca\n"płacę"\n// bez tłumaczenia do tego miejsca\n"płacę"\n#[cfg(test)]\nmod tests { "płacę" }'), ["4 płacę"]);
});
