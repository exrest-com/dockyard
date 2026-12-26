/** Okno bez uwagi człowieka szarzeje, tak jak w macOS (lights.css). */
const mark = () => document.documentElement.classList.toggle("idle", !document.hasFocus());
addEventListener("focus", mark);
addEventListener("blur", mark);
mark();
