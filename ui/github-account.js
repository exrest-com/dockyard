/** Konto w oknie GitHuba: menu pod nazwą konta na dole i logowanie kodem. Konta trzyma program `gh`, my znamy tylko ich nazwy. */
import { face } from "./changes.js";
import { el, invoke } from "./common.js";
import { t } from "./words.js";

const $ = (id) => document.getElementById(id);
const DEVICE = "https://github.com/login/device";
const picture = (login) => `https://avatars.githubusercontent.com/${encodeURIComponent(login)}?size=64`;
const words = (reason) => reason?.message ?? { offline: t("Brak połączenia z GitHubem.", "No connection to GitHub."), missing: t("Nie ma programu GitHub CLI.", "GitHub CLI is not installed.") }[reason?.kind] ?? t("Nie udało się. Spróbuj jeszcze raz.", "It did not work. Try again.");

/* ---- menu ---- */

let turn = 0; // odpowiedź, która przyszła po zamknięciu menu, nic już nie znaczy

export function drawAccount(me) {
  $("account").hidden = !me;
  if (!me || $("account").dataset.login === me.login) return;
  $("account").dataset.login = me.login;
  $("account").replaceChildren(face(me.login, me.avatar), el("span", "name", { textContent: me.login }), el("span", "", { innerHTML: '<svg viewBox="0 0 20 20" aria-hidden="true"><path class="up" d="m6.5 8 3.5-3.5L13.5 8"/><path class="down" d="m6.5 12 3.5 3.5 3.5-3.5"/></svg>' }));
  $("account").title = t(`Konto ${me.login}`, `Account ${me.login}`);
  close();
}

const isOpen = () => !$("accounts").hidden;

function close() {
  turn += 1;
  $("accounts").hidden = true;
  $("account").ariaExpanded = "false";
}

function item(className, parts, action) {
  const node = el("button", className);
  node.setAttribute("role", "menuitem");
  node.append(...parts);
  node.addEventListener("click", action);
  return node;
}

const TICK = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="m5 10.5 3.5 3.5L15 7"/></svg>';
const PLUS = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 4.5v11M4.5 10h11"/></svg>';

function accountItem({ login, active, fine }) {
  const about = el("span", "name", { textContent: login });
  if (!fine) about.append(el("small", "", { textContent: t("Zaloguj się na nim ponownie", "Sign in to it again") }));
  const node = item("", [face(login, picture(login)), about], () => {
    if (active && fine) return close();
    if (!fine) return signIn();
    node.classList.add("going");
    invoke("github_switch", { login }).then(close, (reason) => say(words(reason)));
  });
  node.ariaCurrent = String(active);
  if (active) node.append(el("span", "tick-sign", { innerHTML: TICK }));
  return node;
}

const say = (text) => ($("accounts-note").textContent = text);
const NOTE = t("Zmiana konta działa w całym komputerze: także w gicie i w poleceniach gh.", "This changes the account on the whole computer: also in git and in gh commands.");

async function open() {
  const mine = ++turn;
  const add = item("add", [el("span", "face", { innerHTML: PLUS }), el("span", "name", { textContent: t("Dodaj konto", "Add an account") })], () => signIn());
  $("accounts-list").replaceChildren(el("div", "wait"), add);
  say(NOTE);
  $("accounts").hidden = false;
  $("account").ariaExpanded = "true";
  try {
    const logins = await invoke("github_accounts");
    if (mine !== turn) return;
    // Starsze `gh` nie umie wypisać kont. Wtedy zostaje samo dodawanie.
    $("accounts-list").replaceChildren(...(logins ?? []).map(accountItem), add);
  } catch (reason) {
    if (mine !== turn) return;
    $("accounts-list").replaceChildren(add);
    say(words(reason));
  }
  $("accounts-list").querySelector("button").focus();
}

/* ---- logowanie ---- */

let code = null;
let heard = 0;

export function signIn() {
  close();
  showSigning({ on: true, code: null, trouble: null });
  // Kod przychodzi zdarzeniem. W odpowiedzi jest tylko wtedy, gdy logowanie już trwało.
  invoke("github_sign_in").then((step) => step?.code && showSigning(step), (trouble) => showSigning({ on: false, code: null, trouble }));
}

/** `step` to { on, code, trouble, turn }; bez logowania i bez kłopotu karta znika. Starsze wieści mogą dojść po nowszych. */
export function showSigning(step) {
  if (step?.turn < heard) return;
  heard = step?.turn ?? heard;
  const { on, trouble } = step ?? {};
  code = on ? step.code : null;
  $("signing").hidden = !on && !trouble;
  $("signing").classList.toggle("waiting", Boolean(on && !code));
  $("code").textContent = code ?? "";
  $("code").hidden = Boolean(trouble);
  $("signing-text").textContent = trouble ? words(trouble) : t("Otwórz stronę GitHuba, przepisz tam ten kod i zaloguj się na konto, które chcesz dodać. Reszta zrobi się sama.", "Open the GitHub page, type this code there and sign in to the account you want to add. The rest happens by itself.");
  $("signing-go").textContent = trouble ? t("Spróbuj jeszcze raz", "Try again") : t("Skopiuj kod i otwórz GitHuba", "Copy the code and open GitHub");
  $("signing-go").disabled = Boolean(on && !code);
}

$("signing-go").addEventListener("click", async () => {
  if (!code) return signIn();
  await navigator.clipboard.writeText(code).catch(() => {}); // kod wraca po otwarciu okienka i wtedy można go przepisać
  invoke("github_open", { url: DEVICE }).catch((reason) => console.error(reason));
});
$("signing-stop").addEventListener("click", () => {
  invoke("github_sign_in_stop");
  showSigning(null);
});

$("account").addEventListener("click", () => (isOpen() ? close() : open()));
addEventListener("pointerdown", ({ target }) => isOpen() && !target.closest("#accounts, #account") && close());

/** Escape najpierw zamyka menu. */
export function closeAccounts() {
  if (!isOpen()) return false;
  close();
  $("account").focus();
  return true;
}
