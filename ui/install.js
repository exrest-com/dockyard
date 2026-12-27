/** Guziki „Zainstaluj” i „Zaktualizuj” przy programach, których Dockyard potrzebuje, i postęp obok nich (wygląd w install.css).
 *  Resztę robi src/install.rs, zawsze dopiero po kliknięciu.
 *
 *  const install = createInstall(draw);
 *  wiersz.append(install.progress("codex"), install.button("codex"));   // postęp sam się zmienia, pokazuje i chowa
 *  install.dress(guzik, "codex");                                       // w `draw`, a przy każdym otwarciu install.ask() */
import { el, invoke, listen } from "./common.js";
import { locale, t } from "./words.js";

const NAMES = { claude: "Claude Code", codex: "Codex", gemini: "Antigravity CLI", openbot: "OpenBot", aeri: "Aeri" };

/** Przynoszą własny instalator albo części wspólne dla całego komputera, więc Windows może zapytać o zgodę administratora. */
const ASKS = new Set(["codex", "openbot"]);

/** Instalowanie to też zgoda na warunki, więc mówimy o tym przed kliknięciem. */
export const CONSENT = t("Instalując go, zgadzasz się na warunki jego autorów.", "By installing it you accept the terms of its makers.");
export const TERMS = `${t("Program pobierzemy z oficjalnego źródła.", "The program comes from its official source.")} ${CONSENT}`;

const number = new Intl.NumberFormat(locale, { maximumFractionDigits: 1 });
const OK = '<svg viewBox="0 0 20 20" aria-hidden="true"><path pathLength="1" d="m4.5 10.5 3.6 3.6 7.4-8"/></svg>';

/** Etap zwykłymi słowami, bez liczb. */
function stage({ id, there, stage }) {
  switch (stage) {
    case "downloading": return t("Pobieram", "Downloading");
    case "checking": return t("Sprawdzam pobrany plik", "Checking the downloaded file");
    case "finishing": return t("Kończę", "Finishing");
    case "installing": {
      const words = there ? t("Aktualizuję, to może potrwać minutę", "Updating, this may take a minute") : t("Instaluję, to może potrwać minutę", "Installing, this may take a minute");
      return !there && ASKS.has(id) ? `${words}. ${t("Windows może zapytać o zgodę", "Windows may ask for permission")}` : words;
    }
    default: return t("Przygotowuję", "Getting ready");
  }
}

function amount({ done, all }) {
  if (done === null || done === undefined) return "";
  return all ? t(`: ${number.format(done)} z ${number.format(all)} MB`, `: ${number.format(done)} of ${number.format(all)} MB`) : `: ${number.format(done)} MB`;
}

function finish({ what, version }) {
  const words = { installed: t("Zainstalowano", "Installed"), updated: t("Zaktualizowano", "Updated"), same: t("Nie ma nic nowszego", "There is nothing newer"), done: t("Gotowe", "Done") }[what];
  return version ? `${words}, ${t("wersja", "version")} ${version}` : words;
}

/** Ta sama lista bez postępu: gdy tylko on się zmienił, strona nie ma czego rysować od nowa. */
const outline = (all) => JSON.stringify([...all.values()].map(({ stage, share, done, all, left, ...rest }) => rest));

/** `changed` woła, gdy coś przybyło, ubyło albo właśnie się instaluje. Sam postęp go nie woła. */
export function createInstall(changed) {
  let all = new Map();
  let turn = 0; // odpowiedź na starsze pytanie nie zasłania nowszej ani zdarzenia
  const until = new Map(); // program → kiedy schować wiadomość, że się udało
  const hidden = new Map(); // program → wiadomość, której czas już minął; starsza lista może ją jeszcze przynieść
  const stales = new Set(); // programy, przy których strona prosi o nowszą wersję, choć jej nie widać
  let bars = []; // postępy na stronie; wiersze powstają od nowa, więc stare mają prawo zniknąć
  let timer = 0;

  /** Jak stoi sprawa: `busy`, `done` (udało się przed chwilą), `failed` albo nic. */
  function state(id) {
    const one = all.get(id);
    return !one ? "" : one.busy ? "busy" : until.has(id) ? "done" : one.trouble && step(id, stales.has(id)) ? "failed" : ""; // gdy program już jest i działa, dawny kłopot nic nie znaczy
  }

  function paint() {
    bars = bars.filter((bar) => bar.deref());
    for (const bar of bars) bar.deref()?.show();
  }

  /** Gdy minie czas ostatniej wiadomości, wraca zwykły wygląd. */
  function fade() {
    clearTimeout(timer);
    const next = Math.min(...until.values());
    if (Number.isFinite(next)) timer = setTimeout(() => {
      for (const [id, end] of until) if (end <= performance.now()) {
        until.delete(id);
        hidden.set(id, JSON.stringify(all.get(id)?.ended));
      }
      paint();
      changed();
      fade();
    }, Math.max(0, next - performance.now()) + 20);
  }

  const take = (list, moving = false) => {
    const before = outline(all);
    const busy = [...all.values()].some((one) => one.busy);
    all = new Map((list ?? []).map((one) => [one.id, one]));
    for (const { id, ended, left, trouble } of all.values()) {
      if (!trouble) stales.delete(id);
      if (!ended) for (const kept of [until, hidden]) kept.delete(id);
      else if (!until.has(id) && left > 0 && hidden.get(id) !== JSON.stringify(ended)) until.set(id, performance.now() + left);
    }
    fade();
    paint();
    if (!moving || !busy || outline(all) !== before) changed();
  };
  const ask = async () => {
    const mine = (turn += 1);
    const list = await invoke("install_state").catch(() => null);
    if (mine === turn) take(list);
  };
  listen("install", ({ payload }) => {
    turn += 1;
    take(payload, true);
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
    if (stale && !stales.has(id)) {
      stales.add(id);
      paint();
    }
    button.hidden = !what || state(id) === "done"; // na jego miejscu stoi wtedy, że się udało
    if (button.hidden) return;
    button.dataset.stale = stale && !one.newer ? "yes" : "";
    const words = { install: [id === "aeri" ? t("Pobierz", "Download") : t("Zainstaluj", "Install"), t("Instaluję…", "Installing…")], update: [t("Zaktualizuj", "Update"), t("Aktualizuję…", "Updating…")] }[what];
    button.disabled = one.busy;
    const again = t("Spróbuj ponownie", "Try again");
    const failed = state(id) === "failed";
    button.textContent = one.busy ? words[1] : failed ? again : brief ? words[0] : `${words[0]} ${NAMES[id]}`;
    button.ariaLabel = failed ? `${again}: ${NAMES[id]}` : `${words[one.busy ? 1 : 0]} ${NAMES[id]}`;
    button.title = what === "install" ? TERMS : one.newer ? `${t("Jest wersja", "There is version")} ${one.newer}` : "";
  }

  /** `stale` mówi programowi, że nowszej wersji nie widać, ale ze starą nie da się odczytać limitów. Bez powodu nic by nie zrobił. */
  const start = (id, stale = false) => invoke("install_start", { id, stale }).catch((reason) => {
    const one = all.get(id);
    if (one) one.trouble = String(reason);
    paint();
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

  /** Pasek i zdanie o tym, co się dzieje, jak się skończyło albo co się nie udało. Bez powodu się nie pokazuje.
   *  Strona może go schować na dobre przez `node.dataset.off = "yes"`, gdy ten sam program stoi na niej kilka razy. */
  function progress(id) {
    const node = el("div", "install", { hidden: true, innerHTML: `<i role="progressbar" aria-valuemin="0" aria-valuemax="100"></i><p aria-hidden="true">${OK}<span></span></p><span class="aloud" role="status"></span>` });
    const [bar, line, aloud] = node.children;
    bar.ariaLabel = NAMES[id];
    const write = (place, text) => place.textContent !== text && (place.textContent = text);
    node.show = () => {
      const [now, one] = [state(id), all.get(id)];
      node.hidden = !now;
      node.dataset.state = now;
      if (!now) return write(aloud, "");
      // Czytnik ekranu słyszy każdy etap raz, bez liczb.
      const plain = now === "busy" ? one.trouble || stage(one) : now === "done" ? finish(one.ended) : one.trouble;
      const text = now === "busy" && !one.trouble && one.stage !== "installing" ? `${plain}${amount(one) || "…"}` : plain;
      write(line.lastElementChild, text);
      write(aloud, plain);
      bar.hidden = now !== "busy";
      const known = typeof one.share === "number";
      bar.classList.toggle("known", known);
      bar.style.setProperty("--part", known ? one.share : 0);
      if (known) bar.ariaValueNow = Math.round(one.share * 100);
      else bar.removeAttribute("aria-valuenow");
      bar.ariaValueText = text;
    };
    bars.push(new WeakRef(node));
    node.show();
    return node;
  }

  return { ask, step, state, dress, button, progress, start, check: () => invoke("install_check").catch(() => {}), trouble: (id) => all.get(id)?.trouble ?? "", busy: (id) => Boolean(all.get(id)?.busy) };
}
