import test from "node:test"; import assert from "node:assert/strict"; import { missing } from "./words.mjs";
const found = (text) => missing(text).map(({ line, text }) => `${line} ${text}`);

test("program", () => {
  assert.deepEqual(found('say!("Brak {x}", "No {x}"); pick("Wróć", "Back"); Err("Brak pliku".into())\neprintln!("błąd {}", f("ż"));\n// "ż"\nlet c = \'"\'; r"C:\\ż"'), ["1 Brak pliku", "4 C:\\ż"]);
  assert.deepEqual(found('// bez tłumaczenia od tego miejsca\n"płacę"\n// bez tłumaczenia do tego miejsca\n"płacę"\n#[cfg(test)]\nmod tests { "płacę" }'), ["4 płacę"]);
});

test("names of elements", () => {
  assert.deepEqual(missing('a.id("szkło paska"); text("Szkło"); text("nie działa.")', true).map(({ text }) => text), ["Szkło", "nie działa."]);
  assert.deepEqual(found('a.id("szkło paska"); count(3, ["plik", "pliki", "plików"], ["file", "files"])'), ["1 szkło paska"]);
});
