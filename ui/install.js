/** Guziki „Zainstaluj” i „Zaktualizuj” przy programach, których Dockyard potrzebuje. Resztę robi src/install.rs, zawsze dopiero po kliknięciu. */
import { el, invoke, listen } from "./common.js";
import { t } from "./words.js";

const NAMES = { claude: "Claude Code", codex: "Codex", gemini: "Antigravity CLI", openbot: "OpenBot", aeri: "Aeri" };

/** Instalowanie to też zgoda na warunki, więc mówimy o tym przed kliknięciem. */
export const CONSENT = t("Instalując go, zgadzasz się na warunki jego autorów.", "By installing it you accept the terms of its makers.");
export const TERMS = `${t("Program pobierzemy z oficjalnego źródła.", "The program comes from its official source.")} ${CONSENT}`;

/** `changed` woła, gdy coś przybyło, ubyło albo właśnie się instaluje. */
export function createInstall(changed) {
  let all = new Map();
  let turn = 0; // odpowiedź na starsze pytanie nie zasłania nowszej ani zdarzenia
  const take = (list) => {
    all = new Map((list ?? []).map((one) => [one.id, one]));
    changed();
  };
  const ask = async () => {
    const mine = (turn += 1);
    const list = await invoke("install_state").catch(() => null);
    if (mine === turn) take(list);
  };
  listen("install", ({ payload }) => {
    turn += 1;
    take(payload);
  });

  /** Co da się teraz zrobić: `install`, `update` albo nic. `stale`: limitów nie da się odczytać, więc pomóc może nowsza wersja. */
  function step(id, stale = false) {
    const one = all.get(id);
    if (!one) return null;
    if (!one.there) return "install";
    return one.can && (one.newer || stale || one.busy) ? "update" : null;
  }

  /** Ustawia guzik. `brief`: obok stoi już nazwa programu. */
  function dress(button, id, { stale = false, brief = false } = {}) {
    const [what, one] = [step(id, stale), all.get(id)];
    button.hidden = !what;
    if (!what) return;
    button.dataset.stale = stale && !one.newer ? "yes" : "";
    const words = { install: [id === "aeri" ? t("Pobierz", "Download") : t("Zainstaluj", "Install"), t("Instaluję…", "Installing…")], update: [t("Zaktualizuj", "Update"), t("Aktualizuję…", "Updating…")] }[what];
    button.disabled = one.busy;
    button.textContent = one.busy ? words[1] : brief ? words[0] : `${words[0]} ${NAMES[id]}`;
    button.ariaLabel = `${words[one.busy ? 1 : 0]} ${NAMES[id]}`;
    button.title = what === "install" ? TERMS : one.newer ? `${t("Jest wersja", "There is version")} ${one.newer}` : "";
  }

  /** `stale` mówi programowi, że nowszej wersji nie widać, ale ze starą nie da się odczytać limitów. Bez powodu nic by nie zrobił. */
  const start = (id, stale = false) => invoke("install_start", { id, stale }).catch((reason) => {
    const one = all.get(id);
    if (one) one.trouble = String(reason);
    changed();
  });

  function button(id, look = "quiet") {
    const node = el("button", look, { type: "button", hidden: true });
    node.addEventListener("click", (event) => {
      event.preventDefault(); // w wierszu z przełącznikiem kliknięcie by go przestawiło
      start(id, Boolean(node.dataset.stale));
    });
    return node;
  }

  return { ask, step, dress, button, start, check: () => invoke("install_check").catch(() => {}), trouble: (id) => all.get(id)?.trouble ?? "", busy: (id) => Boolean(all.get(id)?.busy) };
}
