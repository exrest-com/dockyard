/** Dział Połączenia: z czym Dockyard wymienia dane. Kalendarz ma tu całą stronę, a pozostałe, które mają już swoją
 *  w Widgetach, mówią tylko, jak jest, i prowadzą do niej.
 *
 *  const links = createLinks({ row, icons, calendar, go, hover });
 *  links.ask();              // przy każdym otwarciu
 *  links.open("calendar");
 *  links.mark("calendar", true);
 *  `calendar` to gotowa strona, `icons` to rysunki części, a `go(id)` otwiera stronę widgetu. */
import { createTabs } from "./center-tabs.js";
import { el, invoke } from "./common.js";
import { MAKERS } from "./limits-words.js";
import { t } from "./words.js";

const ask = (name) => invoke(name).catch(() => null);

/** Skąd wiadomo, czy jest połączenie: odpowiedź to [czy jest, zdanie]. */
const LINKS = {
  openbot: {
    name: "OpenBot",
    about: t("Agenci na pasku: co robią, rozmowa z nimi i karteczki", "Agents on the bar: what they do, talking to them and notes"),
    async look() {
      const [host, local] = await Promise.all([ask("openbot_server"), ask("openbot_state")]);
      if (host) return [true, `${t("Połączono z serwerem", "Connected to a server")}: ${host}`];
      return local?.installed ? [true, t("OpenBot z tego komputera", "OpenBot from this computer")] : [false, t("Nie połączono", "Not connected")];
    },
  },
  github: {
    name: "GitHub",
    about: t("Zmiany w Twoich repozytoriach, tylko do odczytu", "Changes in your repositories, read only"),
    async look() {
      const news = await ask("github_news");
      if (!news?.on) return [false, t("Widget jest wyłączony", "The widget is off")];
      if (news.trouble) return [false, { missing: t("Brak programu GitHub CLI", "GitHub CLI is missing"), signedOut: t("GitHub CLI czeka na logowanie", "GitHub CLI is waiting to sign in"), offline: t("Brak połączenia", "No connection") }[news.trouble.kind] ?? news.trouble.message];
      return news.ready ? [true, t("Połączono przez GitHub CLI", "Connected through GitHub CLI")] : [false, t("Sprawdzam…", "Checking…")];
    },
  },
  limits: {
    name: t("Konta AI", "AI accounts"),
    about: t("Ile zostało z limitów Claude, Codex i Gemini", "How much is left of the Claude, Codex and Gemini limits"),
    async look() {
      const there = ((await ask("limits_state"))?.sources ?? []).filter(({ who, usage }) => who || usage);
      const makers = Object.keys(MAKERS).map((kind) => [MAKERS[kind][0], there.filter((one) => one.kind === kind).length]).filter(([, count]) => count);
      return makers.length ? [true, `${t("Połączono", "Connected")}: ${makers.map(([name, count]) => (count > 1 ? `${name} (${count})` : name)).join(", ")}`] : [false, t("Nie połączono żadnego konta", "No account is connected")];
    },
  },
  music: {
    name: t("Odtwarzacz", "Player"),
    about: t("Utwór na pasku i sterowanie muzyką", "The track on the bar and music controls"),
    async look() {
      const music = await ask("music_state");
      const place = music?.places?.find(({ id }) => id === music.place);
      return place ? [place.id === "aeri", `YouTube Music: ${place.name}`] : [false, t("Nie wybrano odtwarzacza", "No player is chosen")];
    },
  },
};

export function createLinks({ row, icons, calendar, go, hover }) {
  const now = {}; // z czym jest połączenie
  const states = new Map();

  const pages = Object.entries(LINKS).map(([id, { name, about }]) => {
    const button = el("button", "quiet", { type: "button", textContent: t("Ustawienia", "Settings"), ariaLabel: `${t("Ustawienia", "Settings")}: ${name}` });
    button.addEventListener("click", () => go(id));
    const box = row(name, "", icons(id), button);
    states.set(id, box.querySelector("small"));
    return { id, part: id, name, icon: icons(id), nodes: [box, el("p", "tip", { textContent: about })] };
  });
  const tabs = createTabs([{ id: "calendar", part: "calendar", name: t("Kalendarz", "Calendar"), icon: icons("calendar"), nodes: [calendar] }, ...pages], { label: t("Połączenia", "Connections"), hover });

  function mark(id, on) {
    now[id] = on;
    tabs.mark(now);
  }

  return {
    node: tabs.node,
    open: tabs.open,
    mark,
    ask() {
      for (const [id, { look }] of Object.entries(LINKS)) {
        look().then(([on, text]) => {
          states.get(id).textContent = text;
          mark(id, on);
        });
      }
    },
  };
}
