// What dock.mjs and dock-side.mjs share: the made-up programs, the mouse, the measuring and the summary at the end.
process.env.PREVIEW_LIMIT ??= "170"; // both take longer than the other scripts
export const { look, end, style, sleep } = await import("./preview.mjs");

export const bad = [];
export const check = (ok, name, detail = "") => {
  console.log(ok ? "ok  " : "BAD ", name, detail);
  if (!ok) bad.push(name);
};
export const logs = [];
export const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
// The dock: two pinned programs are running (one of them in use), one pinned is closed on the other side, a running one is not pinned.
export const pins = [
  { name: "Browser", target: "C:\\browser.exe", also: ["c:\\browser.exe"] },
  { name: "Terminal", target: "C:\\term.exe", also: ["c:\\ter\\wt.exe"] },
  { name: "Calc", target: "C:\\calc.exe", also: [] },
  { name: "Mail", target: "C:\\mail.exe", also: [] },
];
export const groups = [
  { target: "C:\\browser.exe", name: "Browser", windows: [{ id: 1, title: "Docs" }], active: true },
  { target: "C:\\ter\\WT.exe", name: "Terminal", windows: [{ id: 2, title: "sh" }], active: false },
  { target: "D:\\Game.exe", name: "Game", windows: [{ id: 3, title: "Game" }], active: false },
  { target: "D:\\Music.exe", name: "Music", windows: [{ id: 4, title: "a" }, { id: 5, title: "b" }], active: false },
];

export const rects = (P, selector) => P.run(`return [...document.querySelectorAll(${JSON.stringify(selector)})].map((n) => { const r = n.getBoundingClientRect(); return { x: r.left, y: r.top, w: r.width, h: r.height, r: r.right, b: r.bottom }; })`);
export const calls = (P, name) => P.run(`return calls.filter(([n]) => n === ${JSON.stringify(name)}).map(([, a]) => a)`);
export const last = async (P, name) => (await calls(P, name)).at(-1);
export const mouse = (P, type, x, y, button = "none", buttons = 0) => P.send("Input.dispatchMouseEvent", { type, x, y, button, buttons, clickCount: 1 });
export const center = (P, selector, index) => P.run(`const r = document.querySelectorAll(${JSON.stringify(selector)})[${index}].getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]`);
export const wait = (ms = 380) => sleep(ms);

/** Moves onto an icon, waits for the magnification to settle, then presses where the icon is now. */
export async function tap(P, selector, index, button = "left") {
  const [x, y] = await center(P, selector, index);
  await mouse(P, "mouseMoved", x, y);
  await wait();
  const [px, py] = await center(P, selector, index);
  await mouse(P, "mousePressed", px, py, button, button === "right" ? 2 : 1);
  await mouse(P, "mouseReleased", px, py, button, 0);
  await wait(200);
}

export const open = `fire("dock", { mode: "open", over: true }); await new Promise((r) => setTimeout(r, 300))`;
export const gap = (n) => ({ name: "Separator", target: `dockyard:gap:${n}`, also: [] });
export const [ga, gb] = [gap(1), gap(2)];
export const BIN = "shell:RecycleBinFolder";
export const away = async (P) => { await mouse(P, "mouseMoved", 5, 5); await P.run(`fire("dock", { mode: "open", over: false })`); await wait(450); };
export const find = async (P, target) => (await P.run(`return [...document.querySelectorAll("[data-target]")].findIndex((n) => n.dataset.target === ${JSON.stringify(target)})`));
export const middle = async (P, target) => center(P, "[data-target]", await find(P, target));

export function finish() {
  console.log(bad.length ? `BAD: ${bad.length} checks failed` : "all checks passed");
  const errors = logs.flat().filter((line) => line && !line.includes("favicon") && !line.includes("404"));
  console.log("errors", JSON.stringify(errors));
  end();
}
