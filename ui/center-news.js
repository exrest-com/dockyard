/** „Co nowego”: opisy wydań jako lista. Tekst przychodzi z GitHuba, więc nigdy nie staje się kodem strony. */
import { el, invoke } from "./common.js";

/** Punkty „- ” zamieniają się w listę, reszta w akapity. Dłuższy punkt ciągnie się w wierszach z wcięciem. */
export function lines(text) {
  const nodes = [];
  for (const line of text.split(/\r?\n/)) {
    const last = nodes.at(-1);
    if (/^[-*] /.test(line)) {
      const item = el("li", "", { textContent: line.slice(2).trim() });
      if (last?.tagName === "UL") last.append(item);
      else {
        const list = el("ul", "");
        list.append(item);
        nodes.push(list);
      }
    } else if (/^\s+\S/.test(line) && last?.tagName === "UL") last.lastElementChild.textContent += ` ${line.trim()}`;
    else if (line.trim()) nodes.push(el("p", "", { textContent: line.replace(/^#+ /, "").trim() }));
  }
  return nodes;
}

function story({ version, notes, when }, title) {
  const day = when && new Date(when).toLocaleDateString("pl", { day: "numeric", month: "long", year: "numeric" });
  const body = notes.trim() ? lines(notes) : [el("p", "", { textContent: "Bez opisu zmian." })];
  return [el("h3", "", { textContent: [title ?? `Wersja ${version}`, day].filter(Boolean).join(", ") }), ...body];
}

/** Co wejdzie z aktualizacją, a pod tym, co już jest. Starsze wydania są zwinięte. */
export async function tell(box, news, ours) {
  const kept = await invoke("update_history").catch(() => []);
  const ahead = news ? [news, ...(news.older ?? [])] : [];
  const [now, before] = [kept.filter(({ version }) => !version || version === ours), kept.filter(({ version }) => version && version !== ours)];
  const nodes = ahead.flatMap((note) => story(note));
  nodes.push(...now.flatMap((note) => story(note, note.version ? `Masz wersję ${ours}` : "Masz też zmiany sprzed następnego wydania")));
  if (before.length) {
    const older = el("details", "");
    older.append(el("summary", "", { textContent: "Wcześniejsze wersje" }), ...before.flatMap((note) => story(note)));
    nodes.push(older);
  }
  box.replaceChildren(...(nodes.length ? nodes : story({ notes: "" }, `Masz wersję ${ours}`)));
}
