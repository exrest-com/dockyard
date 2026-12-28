/** OpenBot na innym komputerze, w Centrum: adres i klucz wkleja się raz, potem widać tylko, z czym jest połączenie.
 *  Klucz zna wyłącznie src/openbot.rs. Ta strona nigdy go nie dostaje z powrotem.
 *
 *  const bots = createServer({ row, say, changed });
 *  bots.ask();   // przy każdym otwarciu
 *  `changed(host)` woła, gdy już wiadomo, czy jest połączenie (`null`: nie ma) */
import { el, invoke, listen, onAway } from "./common.js";
import { t } from "./words.js";

const LINK = '<rect x="3" y="3.500" width="14" height="5.500" rx="1.800"/><rect x="3" y="11" width="14" height="5.500" rx="1.800"/><path d="M6 6.250h.1M6 13.750h.1M9 6.250h5M9 13.750h5"/>';

export function createServer({ row, say, changed }) {
  const node = el("div", "server");
  const panel = el("div", "panel");
  const leave = el("button", "quiet", { type: "button", textContent: t("Rozłącz", "Disconnect"), hidden: true });
  const head = row(t("OpenBot na serwerze", "OpenBot on a server"), "", LINK, leave);
  const about = head.querySelector("small");
  about.setAttribute("role", "status");

  const field = (type, name) => el("input", "", { type, placeholder: name, ariaLabel: name, autocomplete: "off", spellcheck: false, maxLength: 500 });
  const address = field("text", t("Adres (URL)", "Address (URL)"));
  const key = field("password", t("Klucz (API key)", "API key"));
  const join = el("button", "quiet", { type: "submit", textContent: t("Połącz", "Connect") });
  const form = el("form", "server-form");
  form.append(address, key, join);
  form.hidden = true;
  panel.append(head, form);

  const how = el("p", "tip", { textContent: t(
    "W OpenBocie otwórz ustawienia serwera, dział „MCP access”, i wybierz „New connection”. Zaznacz agentów i uprawnienie „Tasks”. Żeby widzieć tu całe rozmowy, rozwiń „Channels, routines and more” i zaznacz też „Chats”. To, co napiszesz, trafi wtedy do rozmowy z agentem, a że czeka on na Twoją zgodę, zobaczysz tylko w OpenBocie. W „Gdzie działa aplikacja” wybierz „Na innym komputerze lub w chmurze”. Skopiuj adres i klucz, bo klucz widać tylko raz, i wklej je tutaj. Potrzebny jest OpenBot 0.96.6 lub nowszy.",
    "In OpenBot open Server Settings, go to MCP access and select New connection. Select the agents and the Tasks permission. To see whole chats here, open Channels, routines and more and select Chats as well. What you write then goes to the chat with the agent, and only OpenBot shows that the agent waits for your consent. In Where the app runs choose On another computer or in the cloud. Copy the URL and the API key, which is shown only once, and paste them here. It needs OpenBot 0.96.6 or newer.",
  ) });
  const risk = el("p", "terms", { textContent: t(
    "Dockyard pyta nim o listę agentów, a z uprawnieniem „Chats” także o rozmowy z nimi, i wysyła im tylko to, co wpiszesz w okienku. Pobrane rozmowy są tylko w pamięci, nigdy na dysku. Klucz pozwala każdemu zlecać im zadania, a z „Chats” także czytać rozmowy, więc nikomu go nie pokazuj. Leży w Menedżerze poświadczeń Windows, a nie w ustawieniach Dockyard. Pytania i odpowiedzi idą przez serwery OpenBota. Każde pytanie, zwykle jedno na minutę, a przy otwartym okienku i oczekiwaniu na odpowiedź agenta częściej, trafia tam na listę „Recent activity”, a mieści się na niej 200 wpisów.",
    "Dockyard asks for the list of agents with it, and with the Chats permission also for the chats with them, and sends them only what you write in the pop-up. The chats it fetches are only in memory, never on the disk. The key lets anybody give them tasks, and with Chats also read the chats, so show it to nobody. It is kept in Windows Credential Manager, not in the Dockyard settings. Questions and answers pass through OpenBot's servers. Each question, usually one a minute and more often while the pop-up is open or an agent works on your message, is put on the Recent activity list there, which holds 200 entries.",
  ) });
  // Uprawnień połączenia nie da się w OpenBocie zmienić, więc trzeba utworzyć nowe.
  const less = el("p", "tip", { hidden: true, textContent: t(
    "Rozmów z OpenBota nie widać, bo to połączenie nie ma uprawnienia „Chats”. Uprawnień nie da się dodać później, więc utwórz w OpenBocie nowe połączenie: ustawienia serwera, „MCP access”, „New connection”. Zaznacz agentów, „Tasks” i „Chats” (jest pod „Channels, routines and more”), a w „Gdzie działa aplikacja” wybierz „Na innym komputerze lub w chmurze”. Potem kliknij tutaj „Rozłącz” i wklej nowy adres i klucz. Stare połączenie możesz w OpenBocie unieważnić.",
    "The chats from OpenBot are not shown, because this connection does not have the Chats permission. Permissions cannot be added later, so make a new connection in OpenBot: Server Settings, MCP access, New connection. Select the agents, Tasks and Chats (it is under Channels, routines and more), and in Where the app runs choose On another computer or in the cloud. Then click Disconnect here and paste the new URL and key. You can revoke the old connection in OpenBot.",
  ) });
  node.append(panel, less, how, risk);

  let host; // `undefined`: jeszcze nie wiadomo
  let allowed = null; // czy połączenie pozwala na rozmowy
  let busy = ""; // trwające polecenie
  let latest;
  let turn = 0;
  let asked = 0; // kiedy padło pytanie, czy na pewno rozłączyć
  const READ = 700; // ms; dwuklik to za mało, żeby zdążyć je przeczytać

  function doubt(on) {
    if (on === Boolean(asked)) return;
    asked = on ? performance.now() : 0;
    leave.textContent = on ? t("Na pewno?", "Are you sure?") : t("Rozłącz", "Disconnect");
    draw();
  }

  function draw() {
    const known = host !== undefined;
    about.textContent = busy ? (busy === "openbot_disconnect" ? t("Rozłączam…", "Disconnecting…") : t("Sprawdzam połączenie…", "Checking the connection…")) : !known ? "" : asked ? t("Rozmowy z agentami znikną z Dockyard, a w OpenBocie zostaną. Kliknij jeszcze raz", "The talks with agents leave Dockyard and stay in OpenBot. Click again") : host ? `${t("Połączono", "Connected")}: ${host}` : t("Pokaż na pasku agentów z innego komputera albo z chmury", "Show agents from another computer or the cloud on the bar");
    leave.hidden = !host;
    form.hidden = !known || Boolean(host);
    how.hidden = risk.hidden = form.hidden;
    less.hidden = !host || allowed !== false;
    for (const one of [address, key]) one.readOnly = Boolean(busy);
    for (const one of [join, leave]) one.ariaDisabled = String(Boolean(busy)); // wyłączony guzik zgubiłby klawiaturę
  }

  const ask = () => (latest = learn());
  async function learn() {
    const mine = (turn += 1);
    const now = await invoke("openbot_server").catch(() => undefined);
    if (mine !== turn || now === undefined) return;
    if (host !== now) allowed = null;
    host = now;
    draw();
    changed(host);
    if (host) permits(mine);
  }

  /** Połączenie jest już widoczne i nie czeka na tę odpowiedź. Gdy program jeszcze jej nie zna, przyśle ją zdarzeniem. */
  async function permits(mine) {
    const chats = await invoke("openbot_chats").catch(() => null);
    if (mine !== turn || !chats || allowed !== null) return;
    allowed = chats.allowed;
    draw();
  }

  async function run(command, args) {
    if (busy) return;
    busy = command;
    say("");
    draw();
    const good = await invoke(command, args).then(() => true, (reason) => {
      say(String(reason));
      return false;
    });
    if (good) address.value = key.value = "";
    ask();
    // Wiadomość z programu mogła w tym czasie zapytać drugi raz, a liczy się ostatnia odpowiedź.
    for (let seen; seen !== latest; ) await (seen = latest);
    busy = "";
    draw();
    if (good) (host ? leave : address).focus({ preventScroll: true });
  }

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    const empty = [address, key].find(({ value }) => !value.trim());
    if (empty) return empty.focus();
    run("openbot_connect", { address: address.value, key: key.value });
  });
  leave.addEventListener("click", () => {
    if (busy) return;
    if (!asked) return doubt(true);
    if (performance.now() - asked < READ) return;
    doubt(false);
    run("openbot_disconnect");
  });
  onAway(leave, () => doubt(false));
  listen("openbot-server", ask);
  listen("openbot-chats", ({ payload }) => {
    allowed = payload.allowed;
    draw();
  });
  draw();
  return { node, ask, joined: () => Boolean(host) };
}
