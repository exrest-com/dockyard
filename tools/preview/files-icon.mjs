// Draws icons/files.png, the icon of the Files window: a folder with sheets in the Dockyard colours. Run it only after changing the drawing.
import fs from "node:fs"; import { look, end } from "./preview.mjs";
const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">
 <defs><linearGradient id="tile" x2="0" y2="1"><stop stop-color="#2b303a"/><stop offset="1" stop-color="#1d2128"/></linearGradient><linearGradient id="front" x2="0" y2="1"><stop stop-color="#74c9b8"/><stop offset="1" stop-color="#4fa292"/></linearGradient></defs>
 <rect x="8" y="8" width="240" height="240" rx="58" fill="url(#tile)"/>
 <path d="M48 84a16 16 0 0 1 16-16h38a16 16 0 0 1 12 5.400L124 84h68a16 16 0 0 1 16 16v78H48z" fill="#3d8577"/>
 <rect x="66" y="88" width="104" height="80" rx="11" fill="#e8705a"/><rect x="82" y="98" width="108" height="80" rx="11" fill="#f2b84b"/>
 <path d="M48 128a14 14 0 0 1 14-14h132a14 14 0 0 1 14 14v46a20 20 0 0 1-20 20H68a20 20 0 0 1-20-20z" fill="url(#front)"/>
 <rect x="70" y="164" width="116" height="12" rx="6" fill="#f4f0e8"/></svg>`;
const P = await look("theme.css", {}, "files", 256, 256);
await P.run(`document.head.innerHTML = "<style>:root { color-scheme: normal !important } html, body { margin: 0; background: transparent } svg { display: block }</style>"; document.body.innerHTML = ${JSON.stringify(svg)}`);
await P.send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
const { result } = await P.send("Page.captureScreenshot", { format: "png" });
fs.writeFileSync("icons/files.png", Buffer.from(result.data, "base64")); end();
