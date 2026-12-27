/** Tekst, który napisał model: rozmowa z asystentem i z agentami OpenBota. */
import { el } from "./common.js";

/** Pogrubienie i `kod`. Zawsze przez węzły tekstowe, bo treść może pochodzić z cudzej strony albo maila. */
function inline(node, source) {
  for (const part of source.split(/(\*\*[^*]+\*\*|`[^`]+`)/)) {
    if (/^\*\*.+\*\*$/.test(part)) node.append(el("b", "", { textContent: part.slice(2, -2) }));
    else if (/^`.+`$/.test(part)) node.append(el("code", "", { textContent: part.slice(1, -1) }));
    else node.append(part);
  }
  return node;
}

/** Akapity, listy i bloki kodu; reszta znaczników zostaje zwykłym tekstem. */
export function format(source) {
  const blocks = [];
  let open = null; // blok, do którego dochodzą kolejne wiersze
  for (const line of source.split("\n")) {
    const fence = /^\s*```/.test(line);
    const item = line.match(/^\s*(?:[-*•]|(\d+)[.)])\s+(.*)/);
    if (open?.tagName === "PRE") {
      if (fence) open = null;
      else open.textContent += (open.textContent && "\n") + line;
    } else if (fence) {
      blocks.push((open = el("pre", "")));
    } else if (item) {
      const tag = item[1] ? "OL" : "UL";
      if (open?.tagName !== tag) blocks.push((open = el(tag, "", item[1] ? { start: Number(item[1]) } : {})));
      open.append(inline(el("li", ""), item[2]));
    } else if (!line.trim()) {
      if (open?.tagName === "P") open = null; // puste wiersze między punktami nie dzielą listy
    } else {
      const words = line.replace(/^#+\s+/, "");
      if (open?.tagName === "P") open.append(el("br", ""));
      else blocks.push((open = el("p", "")));
      inline(open, words);
    }
  }
  return blocks;
}
