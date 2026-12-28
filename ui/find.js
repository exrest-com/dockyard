/** Co pasuje do zapytania: aplikacje, ustawienia i pliki, a do tego działanie, internet i asystent. */
import { invoke } from "./common.js";
import { calculate } from "./calc.js";
import { best, byName } from "./match.js";
import { settings } from "./settings.js";
import { t } from "./words.js";

const SETTINGS_APP = "shell:AppsFolder\\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel";
const draw = (path) => `<svg viewBox="0 0 20 20">${path}</svg>`;
const lens = draw('<circle cx="8.8" cy="8.8" r="5.3"/><path d="m12.8 12.8 4 4"/>');
const sum = draw('<path d="M5 7.5h10M5 12.5h10"/>');
export const spark = draw('<path d="M10 3c.6 4.2 2.8 6.4 7 7-4.2.6-6.4 2.8-7 7-.6-4.2-2.8-6.4-7-7 4.2-.6 6.4-2.8 7-7Z"/>');

let apps = [];
let loadedAt = 0;
let loading = null; // lista w drodze; kto zapyta w tym czasie, też na nią czeka
let assistant = false; // czy asystent może przyjąć polecenie

/** Nowo zainstalowane programy pojawiają się bez restartu, bo lista odświeża się co minutę. */
export async function loadApps() {
  if (Date.now() - loadedAt > 60_000) {
    loadedAt = Date.now();
    loading = invoke("list_apps").then((list) => (apps = list.sort(byName))).finally(() => (loading = null));
  }
  await loading;
  const [{ problem }, parts] = await Promise.all([invoke("agent_state"), invoke("center_state")]);
  assistant = parts.assistant && !problem;
  return apps;
}

function extras(query) {
  const result = calculate(query);
  return {
    sums: result === null ? [] : [{
      name: result,
      place: t("Skopiuj wynik", "Copy the result"),
      target: "calc",
      drawing: sum,
      fixed: true,
      run: () => navigator.clipboard.writeText(result).then(() => invoke("close_popup")),
    }],
    more: [
      ...(assistant ? [{
        name: t(`Zleć asystentowi: „${query}”`, `Ask the assistant: “${query}”`),
        target: "assistant",
        drawing: spark,
        fixed: true,
        opens: "assistant",
        run: () => invoke("ask_assistant", { text: query }),
      }] : []),
      {
        name: t(`Szukaj „${query}” w Google`, `Search “${query}” on Google`),
        target: `https://www.google.com/search?q=${encodeURIComponent(query)}`,
        drawing: lens,
        fixed: true,
      },
    ],
  };
}

/** Śledzi pole tekstowe. `show(query, groups)` dostaje wyniki od razu, a gdy znajdą się pliki, ponownie. */
export function follow(input, show) {
  let turn = 0;
  let timer = 0;
  input.addEventListener("input", () => {
    const query = input.value.trim();
    const mine = ++turn;
    clearTimeout(timer);
    if (!query) return show("", null);
    const { sums, more } = extras(query);
    const found = best(apps, query, 6);
    const pages = best(settings, query, found.length ? 3 : 6)
      .map((page) => ({ ...page, icon: SETTINGS_APP, fixed: true }));
    const groups = { sums, apps: found, pages, files: [], more };
    show(query, groups, true);
    timer = setTimeout(async () => {
      const files = await invoke("find_files", { query });
      if (mine === turn && files.length) show(query, { ...groups, files }, false);
    }, 120);
  });
}
