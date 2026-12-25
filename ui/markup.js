/** Opisy, komentarze i README z GitHuba. To cudza treść w naszym oknie, więc z gotowego HTML bierzemy tylko
 *  znane znaczniki i sami składamy je od nowa. Reszta zostaje samym tekstem. */
import { el } from "./common.js";

const KEPT = new Set("A,B,STRONG,I,EM,CODE,PRE,KBD,SAMP,P,BR,HR,H1,H2,H3,H4,H5,H6,UL,OL,LI,BLOCKQUOTE,TABLE,THEAD,TBODY,TR,TH,TD,DEL,S,SUP,SUB,DETAILS,SUMMARY,IMG,INPUT,DL,DT,DD,DIV,SPAN".split(","));
const DROPPED = new Set("SCRIPT,STYLE,TEMPLATE,IFRAME,OBJECT,EMBED,SVG,MATH,FORM,BUTTON,SELECT,TEXTAREA,VIDEO,AUDIO,LINK,META,BASE,NOSCRIPT,TITLE".split(","));
const NAME = /^[\w.-]+\/[\w.-]+$/;
/** Strony samego GitHuba, których adres wygląda jak repozytorium. */
const NOT_OWNERS = new Set("about,account,apps,codespaces,collections,contact,customer-stories,enterprise,explore,features,login,marketplace,notifications,organizations,orgs,pricing,readme,resources,search,security,sessions,settings,site,solutions,sponsors,stars,topics,trending,users".split(","));

/** `place`: { repo, path (plik, z którego jest treść, albo ""), go(look), open(url), picture(path) → adres obrazka albo null }. */
export function markup(html, place) {
  const page = new DOMParser().parseFromString(html, "text/html"); // nic się tu nie uruchamia ani nie pobiera
  const box = el("div", "text");
  for (const node of page.body.childNodes) copy(node, box, place);
  return box;
}

function copy(node, into, place) {
  if (node.nodeType === Node.TEXT_NODE) return into.append(node.data);
  if (node.nodeType !== Node.ELEMENT_NODE) return;
  const tag = node.tagName.toUpperCase();
  if (DROPPED.has(tag)) return;
  if (tag === "INPUT") {
    if (node.type === "checkbox") into.append(el("i", node.hasAttribute("checked") ? "tick on" : "tick"));
    return;
  }
  if (tag === "IMG") return picture(node, into, place);
  let own = into;
  if (KEPT.has(tag)) {
    own = document.createElement(tag);
    if (tag === "A") link(node, own, place);
    if (tag === "DETAILS") own.open = node.hasAttribute("open");
    if (tag === "OL" && Number(node.getAttribute("start"))) own.start = Number(node.getAttribute("start"));
    if (tag === "TD" || tag === "TH") {
      own.colSpan = Math.min(Number(node.getAttribute("colspan")) || 1, 50);
      own.align = ["center", "right"].find((side) => side === node.getAttribute("align")) ?? "";
    }
    // Kolory kodu GitHub oznacza klasami `pl-…`, a ramki „Note” i „Warning” klasą `markdown-alert`. Innych z zewnątrz nie wpuszczamy.
    const names = [...node.classList].filter((name) => /^(pl-[a-z0-9]+|markdown-alert(-[a-z]+)?)$/.test(name));
    if (names.length) own.className = names.join(" ");
    into.append(own);
  }
  for (const child of node.childNodes) copy(child, own, place);
  if (tag === "A" && !own.hasChildNodes()) own.remove(); // kotwica przy nagłówku, z samą ikoną
}

/** Ścieżka względna liczona od pliku, w którym stoi; `null`, gdy wychodzi poza repozytorium. */
export function resolve(from, path) {
  const parts = path.startsWith("/") ? [] : from.split("/").slice(0, -1);
  for (const part of path.split("/")) {
    if (part === "..") {
      if (!parts.length) return null;
      parts.pop();
    } else if (part && part !== ".") parts.push(part);
  }
  return parts.join("/");
}

function decoded(path) {
  try {
    return decodeURIComponent(path);
  } catch {
    return path;
  }
}

/** Co pokazać w okienku pod tym adresem z github.com, a `null`, gdy tego w nim nie ma. */
export function inside(url) {
  if (url.hostname !== "github.com") return null;
  const [owner, name, kind, id, ...rest] = decoded(url.pathname).split("/").filter(Boolean);
  const repo = `${owner}/${name}`;
  if (!name || !NAME.test(repo) || NOT_OWNERS.has(owner)) return null;
  if (!kind) return { what: "files", repo, branch: null, path: "" };
  const number = /^\d{1,9}$/.test(id ?? "") ? Number(id) : null;
  if (kind === "pull" && number) return { what: "pull", repo, number };
  if (kind === "issues" && number) return { what: "issue", repo, number };
  if (kind === "commit" && /^[0-9a-f]{7,40}$/.test(id ?? "")) return { what: "commit", repo, sha: id };
  if ((kind === "blob" || kind === "tree") && id) return { what: "files", repo, branch: id, path: rest.join("/"), url: url.href };
  if (kind === "actions" && id === "runs" && /^\d+$/.test(rest[0] ?? "")) return { what: "run", repo, id: Number(rest[0]) };
  return null;
}

function link(node, own, place) {
  const href = node.getAttribute("href") ?? "";
  if (!href || href.startsWith("#")) return;
  let action;
  if (/^[a-z][a-z0-9+.-]*:|^\/\//i.test(href)) {
    const url = URL.parse(href, "https://github.com");
    if (url?.protocol !== "https:" && url?.protocol !== "http:") return;
    url.protocol = "https:";
    const look = inside(url);
    own.title = url.href;
    action = look ? () => place.go(look) : () => place.open(url.href);
  } else if (href.startsWith("/")) {
    const url = URL.parse(href, "https://github.com");
    if (!url) return;
    const look = inside(url);
    own.title = url.href;
    action = look ? () => place.go(look) : () => place.open(url.href);
  } else {
    const path = resolve(place.path, decoded(href.split(/[?#]/)[0]));
    if (path === null) return;
    own.title = path;
    action = () => place.go({ what: "files", repo: place.repo, branch: place.branch ?? null, path });
  }
  own.href = "#"; // adres prowadziłby okienko na obcą stronę
  own.addEventListener("click", (event) => {
    event.preventDefault();
    action();
  });
  own.addEventListener("auxclick", (event) => event.preventDefault());
}

function picture(node, into, place) {
  const src = node.getAttribute("src") ?? "";
  const image = el("img", "", { alt: node.getAttribute("alt") ?? "", loading: "lazy", draggable: false });
  for (const side of ["width", "height"]) {
    const size = parseInt(node.getAttribute(side), 10);
    if (size > 0 && !String(node.getAttribute(side)).endsWith("%")) image[side] = Math.min(size, 2000);
  }
  const instead = () => image.replaceWith(image.alt ? el("span", "alt", { textContent: image.alt }) : "");
  image.addEventListener("error", instead);
  into.append(image);
  const absolute = /^https:\/\//i.test(src) ? URL.parse(src) : null;
  const near = absolute && absolute.hostname === "github.com" && absolute.pathname.match(/^\/([^/]+\/[^/]+)\/(?:raw|blob)\/[^/]+\/(.+)$/);
  if (absolute && !near) {
    image.src = absolute.href; // skąd wolno pobierać, pilnuje CSP
    return;
  }
  // Obrazek leży w repozytorium, być może prywatnym, więc czytamy go tak samo jak pliki.
  const path = near ? (near[1] === place.repo ? decoded(near[2]) : null) : /^[a-z][a-z0-9+.-]*:|^\/\//i.test(src) ? null : resolve(place.path, decoded(src.split(/[?#]/)[0]));
  if (!path || !place.picture) return queueMicrotask(instead);
  place.picture(path).then((data) => (data ? (image.src = data) : instead()), instead);
}
