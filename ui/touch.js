/** Krąg w miejscu, które asystent właśnie klika. */
const { invoke } = window.__TAURI__.core;

const play = (id, frames) => document.getElementById(id).animate(frames, { duration: 520, easing: "cubic-bezier(.22, 1, .36, 1)" });
let turn = 0;
await window.__TAURI__.event.listen("touch", async () => {
  const mine = ++turn;
  play("wave", [{ opacity: 1, transform: "scale(.2)" }, { opacity: 0, transform: "scale(1)" }]);
  await play("dot", [{ opacity: 1, transform: "scale(.4)" }, { opacity: 1, transform: "scale(1)", offset: 0.3 }, { opacity: 0, transform: "scale(1)" }]).finished;
  if (mine === turn) invoke("touch_over"); // w tym czasie mogło paść następne kliknięcie
});
invoke("touch_ready"); // asystent mógł kliknąć, zanim strona się wczytała
