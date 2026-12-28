/** Rozmowa z jednym agentem OpenBota na serwerze, w okienku. Treść trzyma i wysyła src/openbot/talks.rs, a całą rozmowę
 *  z OpenBota, jeśli połączenie na nią pozwala, składa src/openbot/chats.rs.
 *
 *  const talk = createTalk({ find, closed });
 *  talk.open(id, straight);   // `straight`: prosto z paska albo z karteczki, a nie z listy
 *  talk.draw();               // zmieniła się lista agentów
 *  `find(id)` podaje agenta z listy, `closed()` woła po powrocie do listy */
import { el, invoke, listen } from "./common.js";
import { format } from "./format.js";
import { settings } from "./gear.js";
import { faceOf } from "./openbot-faces.js";
import { lively } from "./openbot-life.js";
import { doing } from "./openbot-words.js";
import { t } from "./words.js";

const $ = (id) => document.getElementById(id);
const time = new Intl.DateTimeFormat(document.documentElement.lang || "pl", { hour: "2-digit", minute: "2-digit" });
const day = new Intl.DateTimeFormat(document.documentElement.lang || "pl", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
const when = (seconds) => {
  const at = new Date(seconds * 1000);
  return (at.toDateString() === new Date().toDateString() ? time : day).format(at);
};

const weekday = new Intl.DateTimeFormat(document.documentElement.lang || "pl", { weekday: "long", day: "numeric", month: "long" });
const PAUSE = 60 * 60; // po takiej przerwie w rozmowie znów widać godzinę
/** „Dziś, 12:40”, „Wczoraj, 9:05” albo „piątek, 25 grudnia, 9:05”. */
function caption(seconds) {
  const at = new Date(seconds * 1000);
  const days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(at).setHours(0, 0, 0, 0)) / 86_400_000);
  return `${days === 0 ? t("Dziś", "Today") : days === 1 ? t("Wczoraj", "Yesterday") : weekday.format(at)}, ${time.format(at)}`;
}

/** Czemu nie widać całej rozmowy i gdzie to zmienić. */
export function hint() {
  const node = el("div", "hint");
  const show = el("button", "again", { type: "button", textContent: t("Pokaż, jak to włączyć", "Show how to turn it on") });
  show.addEventListener("click", () => settings("openbot"));
  node.append(el("p", "", { textContent: t("Rozmów z OpenBota tu nie widać, bo połączenie nie ma uprawnienia „Chats”.", "The chats from OpenBot are not shown here, because the connection does not have the Chats permission.") }), show);
  return node;
}

/** Powody z OpenBota i z połączenia zamienione na zdania. */
function reason(why) {
  switch (why) {
    case "away": return t("Serwer nie odpowiedział. Nie wiadomo, czy wiadomość dotarła, ale ponowne wysłanie nie zrobi z niej dwóch.", "The server did not answer. The message may have arrived, but sending it again will not make two of it.");
    case "refused":
    case "access_denied": return t("Serwer nie przyjmuje już klucza. Połącz go od nowa w ustawieniach widgetu, pod zębatką.", "The server no longer accepts the key. Connect it again in the widget settings, under the gear.");
    case "rate_limited": return t("To połączenie wykorzystało limit zadań na godzinę ustawiony w OpenBocie.", "This connection has used the hourly limit of tasks set in OpenBot.");
    case "concurrency_limited": return t("To połączenie ma już tyle zadań naraz, na ile pozwala OpenBot. Poczekaj, aż któreś się skończy.", "This connection already has as many tasks at once as OpenBot allows. Wait until one ends.");
    case "budget_limited": return t("To połączenie wykorzystało budżet ustawiony w OpenBocie.", "This connection has used the budget set in OpenBot.");
    case "waiting_for_person": return t("Agent czeka na Twoją zgodę albo odpowiedź w OpenBocie. Dopiero potem przyjmie następną wiadomość.", "The agent waits for your approval or answer in OpenBot. It takes the next message only after that.");
    case "provider_unavailable": return t("Model tego agenta nie działa teraz na serwerze.", "This agent's model does not work on the server now.");
    case "not_found": return t("Klucz nie obejmuje już tego agenta.", "The key no longer covers this agent.");
    default: return t("OpenBot nie przyjął tej wiadomości.", "OpenBot did not take this message.");
  }
}

export function createTalk({ find, closed }) {
  const [box, log, text, send] = [$("talk"), $("log"), $("text"), $("send")];
  let agent = null; // numer
  let direct = false;
  let said = [];
  let chat = null; // cała rozmowa z OpenBota
  let allowed = null; // czy połączenie na nią pozwala
  let drawn = "";
  let first = ""; // najstarsza pokazana wiadomość
  let face = "";
  let turn = 0;
  const drafts = new Map();
  const move = lively($("face"));

  function draw() {
    if (!agent) return;
    const now = find(agent);
    const name = now?.name ?? t("Agent", "Agent");
    if ($("whom").textContent !== name) $("whom").textContent = $("whom").title = name;
    const does = now ? doing(now, new Date()) || (now.status === "ready" ? t("wolny", "free") : "") : t("nie ma go teraz na liście", "not on the list now");
    if ($("does").textContent !== does) $("does").textContent = does;
    const key = `${agent} ${now?.status}`;
    if (key !== face) $("face").replaceChildren(faceOf({ id: agent, status: now?.status }));
    face = key;
    move(true);
    if (chat) show(); // na końcu rozmowy widać, czy agent pracuje
  }

  function message({ by, text: words, at }) {
    if (by === "person") return el("div", "mine", { textContent: words, title: when(at) });
    if (by === "system") return el("p", "state", { textContent: words, title: when(at) });
    const node = el("div", `answer ${by}`, { title: when(at) });
    if (by === "other") node.append(el("p", "state", { textContent: t("Od innego agenta", "From another agent") }));
    node.append(...format(words));
    return node;
  }

  /** Rozmowa z OpenBota, a pod nią to, czego jeszcze w niej nie widać. */
  function whole(busy) {
    const nodes = [];
    if (chat.more) {
      const older = el("button", "again older", { type: "button", textContent: t("Wcześniejsze wiadomości", "Earlier messages") });
      older.addEventListener("click", async () => {
        if (older.ariaDisabled === "true") return;
        older.ariaDisabled = "true";
        older.textContent = t("Pobieram…", "Fetching…");
        await order("openbot_older", { agent }); // po nowych wiadomościach ten guzik jest już zastąpiony drugim
        older.ariaDisabled = "false";
        older.textContent = t("Wcześniejsze wiadomości", "Earlier messages");
      });
      nodes.push(older);
    }
    let last = 0;
    for (const line of chat.lines) {
      if (line.at - last > PAUSE || new Date(line.at * 1000).toDateString() !== new Date(last * 1000).toDateString()) nodes.push(el("p", "day", { textContent: caption(line.at) }));
      last = line.at;
      nodes.push(message(line));
    }
    nodes.push(...said.flatMap(bubble));
    if (chat.trouble) nodes.push(el("p", "state bad", { textContent: ["refused", "access_denied", "not_found"].includes(chat.trouble) ? reason(chat.trouble) : t("Nie udało się pobrać nowych wiadomości z OpenBota. Dockyard spróbuje jeszcze raz.", "The new messages could not be fetched from OpenBot. Dockyard will try again.") }));
    else if (busy && !said.length) nodes.push(el("p", "state going", { textContent: t("Agent pracuje…", "The agent is working…") }));
    if (nodes.length) return nodes;
    return [chat.loading ? el("p", "empty state going", { textContent: t("Pobieram rozmowę z OpenBota…", "Fetching the chat from OpenBot…") }) : el("p", "empty", { textContent: t("Nie ma tu jeszcze żadnej wiadomości. Napisz pierwszą, a zobaczysz ją też w OpenBocie.", "There are no messages here yet. Write the first one, and you will see it in OpenBot as well.") })];
  }

  function bubble(one) {
    const nodes = [el("div", "mine", { textContent: one.text, title: when(one.at) })];
    const line = (words, name = "") => nodes.push(el("p", `state ${name}`, { textContent: words }));
    switch (one.state) {
      case "sending": line(t("Wysyłam…", "Sending…"), "going"); break;
      case "going": one.why ? line(reason(one.why), "bad") : line(t("Agent pracuje nad tym…", "The agent is working on it…"), "going"); break;
      case "needsPerson": line(t("Agent czeka na Twoją zgodę albo odpowiedź. Dasz ją tylko w OpenBocie.", "The agent waits for your approval or answer. You can give it only in OpenBot."), "needs"); break;
      case "failed": line(t("Agent nie skończył tego zadania. Szczegóły są w OpenBocie.", "The agent did not finish this task. The details are in OpenBot."), "bad"); break;
      case "done": {
        const answer = el("div", "answer", { title: one.ended ? when(one.ended) : "" });
        if (one.answer) answer.append(...format(one.answer));
        else answer.append(el("p", "state", { textContent: t("Gotowe, bez odpowiedzi.", "Done, without an answer.") }));
        nodes.push(answer);
        break;
      }
      case "unsent": {
        line(reason(one.why), "bad");
        const again = el("button", "again", { type: "button", textContent: t("Wyślij jeszcze raz", "Send again") });
        again.addEventListener("click", () => {
          text.focus();
          order("openbot_say_again", { agent, request: one.request });
        });
        nodes.push(again);
      }
    }
    return nodes;
  }

  function show() {
    const busy = Boolean(chat) && find(agent)?.status === "working";
    const next = JSON.stringify([agent, said, chat, allowed, busy]);
    // To, na co jeszcze czekamy, zostaje także w nowej rozmowie, więc bez niczego skończonego nie ma co zaczynać.
    $("fresh").hidden = Boolean(chat) || said.every(({ state }) => ["sending", "going", "needsPerson"].includes(state)) || said.some(({ state }) => state === "sending");
    if (next === drawn) return;
    const below = log.scrollHeight - log.scrollTop;
    const low = below - log.clientHeight < 50;
    const same = drawn.startsWith(JSON.stringify([agent]).slice(0, -1));
    drawn = next;
    const longer = first && chat && chat.lines[0]?.id !== first && chat.lines.some(({ id }) => id === first);
    first = chat?.lines[0]?.id ?? "";
    log.replaceChildren(...(allowed === false ? [hint()] : []), ...(chat ? whole(busy) : said.length ? said.flatMap(bubble) : [el("p", "empty", { textContent: t("Napisz, co agent ma zrobić. Zajmie się tym jako osobnym zadaniem, a odpowiedź pojawi się tutaj.", "Write what the agent should do. It takes it as a separate task, and the answer appears here.") })]));
    if (longer) log.scrollTop = log.scrollHeight - below; // starsze przybyły na górze, a czytany wiersz zostaje na miejscu
    else if (low || !same) log.scrollTop = log.scrollHeight;
  }

  async function read() {
    const [mine, id] = [(turn += 1), agent];
    const talk = await invoke("openbot_talk", { agent: id, seen: true }).catch(() => null);
    if (mine !== turn || id !== agent || !talk) return;
    [said, chat, allowed] = [talk.said, talk.chat ?? null, talk.allowed ?? null];
    show();
  }

  function order(name, args) {
    $("wrong").textContent = "";
    return invoke(name, args).then(() => true, (trouble) => {
      if (args.agent === agent) $("wrong").textContent = String(trouble);
      return false;
    });
  }

  function grow() {
    text.style.height = "auto";
    text.style.height = `${Math.min(text.scrollHeight, 120)}px`;
    send.disabled = !text.value.trim();
  }

  function keep() {
    if (agent) text.value.trim() ? drafts.set(agent, text.value) : drafts.delete(agent);
  }

  function open(id, straight = false) {
    direct = straight;
    if (id !== agent) {
      keep();
      [agent, said, chat, first, text.value, $("wrong").textContent] = [id, [], null, "", drafts.get(id) ?? "", ""];
      log.replaceChildren(); // cudza rozmowa nie może tu mignąć
      drawn = "";
      if (!straight) invoke("openbot_turn", { agent: id });
    }
    box.hidden = false;
    document.body.classList.add("talking");
    draw();
    grow();
    read();
    text.focus();
  }

  function close() {
    if (!agent) return;
    const id = agent;
    keep();
    agent = null;
    turn += 1;
    box.hidden = true;
    move(false);
    document.body.classList.remove("talking");
    invoke("openbot_turn", { agent: null });
    closed(id);
  }

  $("back").addEventListener("click", close);
  $("fresh").addEventListener("click", () => {
    order("openbot_talk_end", { agent });
    text.focus();
  });
  text.addEventListener("input", grow);
  text.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" || event.shiftKey || event.isComposing) return;
    event.preventDefault();
    $("say").requestSubmit();
  });
  $("say").addEventListener("submit", (event) => {
    event.preventDefault();
    const [words, id] = [text.value.trim(), agent];
    if (!words || !id) return text.focus();
    [text.value, drawn] = ["", `${drawn} `];
    drafts.delete(id);
    grow();
    log.scrollTop = log.scrollHeight; // swoją wiadomość każdy chce widzieć
    order("openbot_say", { agent: id, text: words }).then((good) => {
      // Nie zapisało się nawet u nas, więc tekst wraca, o ile nikt nie zaczął pisać następnego.
      if (good || (id === agent && text.value)) return;
      drafts.set(id, words);
      if (id === agent) [text.value] = [words];
      grow();
    });
    text.focus();
  });
  listen("openbot-talk", ({ payload }) => {
    if (agent && shown() && (!payload || payload === agent)) read();
  });
  const shown = () => document.visibilityState === "visible" && !document.documentElement.classList.contains("asleep");

  return {
    open, close, draw, read,
    /** Zwraca, czy klawisz Escape został tu zużyty. */
    escape() {
      if (!agent || direct) return false;
      close();
      return true;
    },
    is: () => agent,
    rest() {
      keep();
      move(false);
      return Object.fromEntries(drafts);
    },
    recall: (kept) => Object.entries(kept ?? {}).forEach(([id, words]) => drafts.has(id) || drafts.set(id, words)),
  };
}
